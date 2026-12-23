# Brief 66: Choosing the addresses a service listens on (step 13f, slice BL6)

Settings > Network's two address sections (Web UI, Gateway) and the instance page's Address section
stop taking one `ip:port` text. Each becomes a **choice of where to listen** (all interfaces, or
localhost and/or named interfaces) plus a **Port** field; the instance page adds a **Dynamic** box that
lets the manager draw the port from the node's range and keep it. A choice that includes a public
address asks first; a new address or port for a running instance asks first, then saves and restarts
it. This brief replaces DA4 (`ARCHITECTURE.md` "Amendment: a default address for an instance") and
brief 57's address text and question (its confirm group, warnings and Moved panel stay, reworded).

Grounded in:
- `ARCHITECTURE.md` 13f "Bind addresses as a choice, and a dynamic port" (lines ~6637 to 6940): the
  grammar `all` | `localhost` and interface names (canonical `localhost, eno1`), `all` never combined,
  a loopback interface refused by name, the scope classes, the urls rule (4), the security text (5:
  "every choice other than localhost carries the line that the service is reachable from the network
  over plain HTTP"; a public address warned and confirmed), and the user's decisions of 2026-12-10
  (1 (b) earlier addresses converted at the manager's start, 2 (a) localhost combines with
  interfaces, 3 (a) warn and confirm, 4 (a) an instance does not follow an interface change, 5 (a)
  Dynamic on instances only, 6 no "default" checkbox, 7 (a) Windows friendly names).
- The user (2026-12-10/11): the address is a list; the port a separate field; on the instance page
  only a checkbox labelled **"Dynamic"** (not "Dynamic port"); the old default checkbox is gone; a
  public address asks for confirmation; saving a different address or port of a RUNNING instance
  asks that it will restart and, at OK, saves and restarts it; a stopped one just saves.
- The bff as built by BL5 (`crates/bff/src/node.rs` `interfaces`, `settings_write`, `moved_bind_url`;
  `crates/bff/src/instances.rs` `set_address`, `refusal_answer`; `crates/bff/tests/bl5_bind_routes.rs`):
  - `GET /api/node/interfaces` answers `[{name, up, loopback, addresses: [{ip, scope}]}]`, `scope` one
    of `loopback`, `link-local`, `private`, `public`; failures 401 `session-required`, 503
    `client-unavailable`, 502 `client-other`.
  - `PUT /api/settings/{web.listen|gateway.listen}` takes `{value: {bind, port}, expected}`; 204, or
    200 `{url}` when the web UI moves; 422 `{key, args, field}` with `field` the setting's name; 409
    `node-setting-changed`.
  - `PUT /api/instances/{id}/address` takes `{bind, port, dynamicPort}` (`port` `null` when
    `dynamicPort`); 200 `{running, notConverged}` (no read-back of `bind` or `port` yet: BL5b); 422
    `bind-*` with `field` `"bind"`; 422 `invalid-port`; 409 `address-in-use` `[instance]`,
    `gateway-port-in-use`, `bff-port-in-use`, `stale-revision`; 503 `no-free-port` `[first, last]`;
    422 `engine-ports-invalid` `[value]`; 404 `client-no-instance`.
  - `GET /api/instances` rows carry `bind` (canonical, `""` when the section has none) and
    `dynamicPort`, beside `hostname` and `port`.
- `fe/DESIGN.md` 5.2 (Field, Checkbox list, Radio group, Default box, Section save, Confirm in place,
  Moved panel, Notice, Clash line, Restart offer), 6, 7, 8; briefs 55 (Section save, NS4c.2 to
  NS4c.12), 57 (the web UI's move), 64 (LO.7 note while clean, LO.9 the local warning), 65 (the
  shared `SaveSection`), 26.14 and 30 (the instance Address section and its status), 56 RO.14 (the
  restart lines a head run ends).
- `pai` does the same through the same verbs (BL5): `pai node set web-listen|gateway-listen --bind
  <all|localhost|names> --port <n>`, `pai instance address <I> --bind <...> (--port <n> |
  --dynamic-port)`, `pai node interfaces`. Differences on purpose: `pai` keeps the names in the order
  typed and asks nothing (it is scripted); the page writes localhost first, then the ticked interfaces
  in the list's order (decision 4), and asks where this brief says.

## 0. Before this brief can be built (not UI: for the coordinator)

What BL2 and BL5 left out and the page needs. Without P1 the page cannot show the saved choice nor
send a save that is not refused as changed.

- **P1, `GET /api/settings`**: the `web.listen` and `gateway.listen` rows gain the fields the
  architecture lists for `NodeSettings` (section (3), "NodeSettings() rows ... gain"): `bind`
  (canonical text, or `null` while the file holds an earlier `Listen`), `port` (number, or `null`),
  `legacy` (the `Listen` literal, or `null`), `revision` (the opaque text `setting_revision` already
  computes, sent back as `expected`) and `urls` (array of strings, `pai_core::bind::urls`). Today the
  rows carry only `value` (the `Listen` line, absent after the conversion), `effective` (one address)
  and `reason`, and `listen_expected_current` accepts no value the page can hold once `Bind` exists:
  measured on this node, `/etc/private-ai/bff.ini` and `gateway.ini` already read `Bind = all`.
- **P2, `GET /api/instances`**: each row's `urls` (BL5b, planned). The Overview tile's and the
  instance header's address link read it (66c BI.11); today both read `hostname`, which the
  conversion removed, so every converted instance shows "Reachable only from the server machine
  itself" whatever its bind.
- **P3 (defect, the manager)**: a `{bind, port}` settings save judges the port as the synthetic
  literal `0.0.0.0:<port>` and refuses `node-listen-unavailable` with the JSON value as its argument
  (`service.rs` `judge_listen_choice`, `probe_bind_choice`), so an argument names an address the user
  never chose. This brief's texts for those keys use the port the page sent, not the argument, so the
  page does not wait for the fix; the CLI shows the arguments and does.

## 1. Decisions

1. **One control, the Bind choice, on all three sections** (new in `fe/DESIGN.md` 5.2). A field
   whose legend is "Listens on" holds two radios, **All interfaces** and **Only these**, and under
   Only these a Checkbox list: **localhost** first, then every non-loopback interface the manager
   lists, each with its addresses and state as a described line. Why radios over one list with an
   "All" box (question Q1): `all` excludes every other member, and a box that unticks others breaks
   what a checkbox means; the radio says "either everything or a set" in its own role. Under All
   interfaces the checkboxes stay visible and `disabled` with their ticks kept, so choosing All by
   mistake and back loses nothing (the Default box's rule, preference) and the list does not jump.
2. **The reach line follows the selection, live.** Under the list one paragraph says what the
   selection does: localhost alone, "Reachable only from the server machine itself."; anything else,
   "Reachable from other machines, over plain HTTP ...". It describes what the field holds now, so it
   is never stale and shows while dirty too (this narrows brief 64 LO.7, which hid the loopback note
   while dirty because it described the saved value).
3. **The Port is its own field.** On Settings a plain text input; on the instance page a Default box
   whose box is labelled **Dynamic**: ticked, the input is disabled and shows the port the instance
   has (the drawn one); unticked, the input is editable and starts at that port. The earlier
   `default` box of the two Settings sections goes (user, decision 6).
4. **The page writes a canonical order**: `localhost` first, then the ticked interfaces in the order
   the list shows (the manager's), joined `, ` (question Q4).
5. **Asking first, one rule for the three sections.** A Save opens a Confirm in place (`fe/DESIGN.md`
   5.2, verb `.primary`) instead of writing when:
   - the section is the Web UI's (always, brief 57: the save ends the page);
   - the section is an instance's, the instance is running (its state `active`, `activating` or
     `reloading`), and the choice or the typed port differs from the saved one, or Dynamic is newly
     ticked (the port may move); or
   - the choice includes a public address: an address of scope `public` on a ticked interface, or
     All interfaces on a machine where any non-loopback interface has one.
   Otherwise Save writes at once, as today. One group per save, its Notices listing every reason
   that applies (public, local, network, unsaved), never two questions in a row.
6. **A running instance restarts through the page's own Restart.** At "Save and restart" the section
   writes; on a 2xx whose `running` names this instance (the manager says its render moved) the
   section asks the page to run its head Restart, exactly as a click on it (its status, polling,
   failure text and the 56 RO.14 counters). When `running` does not name it (ticking Dynamic kept
   the port), nothing restarts and the status says so. Not a Restart offer button: the user already
   said yes in the group (user, 2026-12-10: "at OK saves and restarts it").
7. **The Gateway asks only for a public address** (question Q3). Its save already restarts a running
   gateway, as today, and the gateway carries no conversation state to lose.
8. **The interface list is read once per page arrival**, `GET /api/node/interfaces`, shared by the
   two Settings sections, its own on the instance page; read again by the section's "Read the
   interfaces again" button after a failed read, and after a save refused `bind-interface-unknown` or
   `bind-no-address`. Not polled (nothing on the page depends on a change within seconds).
9. **The page checks only what it must to build the body**: a mode chosen, Only these with at least
   one tick, a port of digits from 1 to 65535 (Settings) or, Dynamic unticked, on the instance page
   (as today). Every other rule (1024 and up for the two services, the engine range, names, addresses)
   is the manager's (principle 2), its refusals shown under the field they name.

## 2. The Bind choice (shared by 66a, 66b, 66c)

### 2.1 What the user sees (1280 px; at 320 px the label column stacks above, as every Field)

    Listens on          (•) All interfaces
                            Every address of this machine, IPv4 and IPv6, including ones it gets later.
                        ( ) Only these
                            [x] localhost
                                127.0.0.1, ::1
                            [ ] eno1
                                192.168.50.210, 2001:db8::7 (public)
                            [ ] wlan0
                                down; no address now
                        Reachable from other machines, over plain HTTP: what is sent to it crosses
                        the network unencrypted.
    Port                [ 23601 ]                      (instance: [x] Dynamic [ 8600 ] disabled)

- **Markup**: one `fieldset.field` named by its legend `bind-legend` (the legend holds one
  `span.field-label`, `fe/DESIGN.md` Field); after it ONE column wrapper (the playbook's pitfall: a
  `.field` fieldset's later children land in the label column) holding the two radio labels, the All
  hint (`p.muted`, the All radio's `aria-describedby`), the `ul.check-list role="list"` indented under
  Only these, the read state line or button (2.3), and the reach line. The radios share one `name`
  per section; checking one writes nothing (3.2.2).
- **Rows**: each `li` has a `label.check` with the checkbox and its name in a span (localhost's text
  `bind-localhost`; an interface's name as the manager gives it, monospace, weight 600 like the GPU
  ids, `overflow-wrap: anywhere` and `min-width: 0`: a Windows friendly name may be long), then a
  `p.muted` line, the checkbox's `aria-describedby`:
  - localhost: the addresses of the read's loopback interface(s) (`loopback: true`), IPv4 then IPv6,
    joined `, `; before the read answers or when it failed, the fixed `127.0.0.1, ::1` (addresses,
    not strings);
  - an interface: its IPv4 and its non-link-local IPv6 addresses in read order, joined `, `, each of
    scope `public` written `bind-address-public` ("{0} (public)"); prefixed `bind-iface-down` and `; `
    when `up` is false; `bind-iface-no-address` when it has no listed address;
  - a name the saved choice holds that the read does not list (an unplugged NIC: the manager keeps it,
    `checks::bind_value`'s exemption): its row is kept, ticked, after the listed ones, with
    `bind-iface-missing`.
  Interfaces with `loopback: true` get no row of their own (the manager refuses them by name;
  localhost stands for them). A down interface or one with no address is offered and tickable
  (question Q5): the manager refuses only a choice that resolves to nothing as a whole.
- **States of the control**: All checked: the checkboxes `disabled`, ticks kept. Only these checked:
  enabled. Neither (an earlier address not converted, 2.4): both radios unchecked, checkboxes
  enabled, nothing ticked.
- **The reach line** (`p.intro`, id `<id>-reach`, in the description of both radios): Only these
  with localhost alone ticked: `instance-address-local` (kept key). All, or any interface ticked:
  `bind-reach-network`. No mode, or Only these with nothing ticked: no line.

### 2.2 Dirty, value, checks

- The section's value: mode `all` sends `bind: "all"`; mode Only these sends the canonical list
  (decision 4). Dirty when that text or the port differs from the saved one (Settings: the row's
  `bind` and `port`; instance: the row's `bind`, `port` and `dynamicPort`). Unticking a box and
  ticking it back is clean again.
- Page checks at Save, in this order, the focus on the first failing control, its error under the
  field (Field Error, `role="alert"`, the marked control `aria-invalid` and described by it, 3.3.1):
  1. no mode chosen: `bind-error-choose`, marks and focuses the All radio;
  2. Only these with nothing ticked: `bind-error-none`, marks and focuses the localhost box;
  3. the port (Settings; instance with Dynamic unticked): empty `field-error-required`, else not
     digits or outside 1 to 65535 `field-error-port`; marks and focuses the port input.
- Any edit of the choice or the port clears the field errors and closes an open confirm group
  silently while no write runs (brief 57 WA.2).

### 2.3 The interface read's states

- **Pending**: the localhost row shows (with the fixed addresses); in place of the interface rows one
  `p.muted` `bind-reading`. Rows of saved names show (ticked, no line) so the saved value is visible.
- **Answered, no non-loopback interface**: `p.muted` `bind-none-found` after the localhost row.
- **Failed** (any non-2xx but 401, or no answer): `p.muted` `bind-read-failed`, then a `.secondary`
  button `bind-read-again`; saved names keep their ticked rows with no line. The save still works
  (the manager judges). A 401 is the section's Sign in, as a save's 401 (55 NS4c.8).
- **Read again** replaces the line with `bind-reading`, keeps the focus on the button until the
  answer, then puts it on the first checkbox of the list (enabled) or the All radio.
- No public check is possible while the list is unread: the public Notice (2.5) does not show then
  (accepted limit: the warning cannot name what the page does not know).

### 2.4 An earlier address the manager did not convert

The manager converts earlier single addresses at its start, keeping a literal no interface holds
(BL2). Such a row (`bind` `null`, `legacy` a literal; instance `bind` `""` with a `hostname`, or with
neither) shows the control with no mode chosen and one Notice (`triangle-alert`) above the control,
inside the field: `settings-bind-legacy` (Settings, args the file name `bff.ini`/`gateway.ini` and the
literal), `instance-bind-legacy` (instance with a `hostname`) or `instance-bind-from-profile` (instance
with neither). The port field starts at the row's `port` (Settings: the literal's port). The Notice goes
after the first save.

### 2.5 Confirm group Notices (decision 5)

Each a Notice (`triangle-alert`) between the question and the buttons, listed in the group's
`aria-describedby`, shown only when it applies, in this order:
- **public**: `bind-public-web`, `bind-public-gateway` or `bind-public-instance`, `{0}` the public
  addresses of the choice joined `, ` (for All: every public address of every non-loopback interface);
- **local** (Web UI only, brief 64 LO.9, reworded): the page is not on loopback and the choice is
  localhost alone: `settings-web-move-local` with the way-back command;
- **network** (Web UI only): the saved choice is localhost alone, the new one is not, and no public
  Notice shows: `settings-web-move-bind-network`, `{0}` the choice words;
- **unsaved** (Web UI only, kept): `settings-web-move-unsaved`.

**Choice words** in every sentence below: `bind-words-all` for all; otherwise `bind-localhost` and the
names joined `, `. **Port and choice** read "port 23601 on localhost, eno1" (port first, so the comma
list ends the clause).

## 3. Slice 66a: the shared control and the Gateway section (criteria BC)

The Gateway section (`settings-gateway`) leaves `SaveSection`'s Default box for the Bind choice and a
Port field; the range section and the models folder keep `SaveSection` unchanged. Settings > Gateway's
Client base URL follows the row's `urls`.

- **BC.1** The Network page reads `GET /api/node/interfaces` once at arrival, beside `/api/settings`,
  and both address sections render from the one answer (2.3). The Gateway section shows `h2`, intro
  (`settings-gateway-intro`, reworded), the Bind choice, the Port field (`settings-port`), Save
  (`settings-gateway-save`), status and alert, in that DOM and Tab order.
- **BC.2** From a row `{bind: "localhost, eno1", port: 23600}` and the BL5 fixture list (eno1 up with
  192.168.50.210 private, fe80::7 link-local, 2001:db8::7 public; wlan0 down with none): Only these
  checked, localhost and eno1 ticked, wlan0 unticked; eno1's line reads `192.168.50.210, 2001:db8::7
  (public)` (no fe80), wlan0's `down; no address now`; no row for a `loopback: true` interface; port
  `23600`.
- **BC.3** `bind: "all"`: All checked, every checkbox `disabled`, ticks unchanged; checking Only these
  enables them with the ticks they had. Each checkbox's accessible name is its name alone, its
  description its line (`getByRole('checkbox', { name: 'eno1' })`, description containing
  `(public)`).
- **BC.4** The reach line follows the selection without a save: localhost alone gives
  `instance-address-local`; ticking eno1 gives `bind-reach-network`; All gives `bind-reach-network`;
  unticking all under Only these removes it.
- **BC.5** A saved name the list lacks (`bind: "eth9"`) shows a ticked `eth9` row with
  `bind-iface-missing`; saving it unchanged-but-for-port sends `bind: "eth9"`.
- **BC.6** Save sends `PUT /api/settings/gateway.listen` with `{"value": {"bind": <canonical>,
  "port": <number>}, "expected": <row.revision>}`: ticking eno1 then localhost sends `"localhost,
  eno1"`; All sends `"all"`. A clean section's Save is `aria-disabled` and sends nothing.
- **BC.7** Page checks (2.2): Only these with nothing ticked shows `bind-error-none` and focuses the
  localhost box (marked `aria-invalid`); port `80a` shows `field-error-port` on the port input; no
  request is sent.
- **BC.8** Public: ticking eno1 (it holds 2001:db8::7, public) and pressing Save opens the confirm
  group (question `bind-public-question`, verbs `bind-confirm-save` and `confirm-cancel`, focus on
  Cancel) with the Notice `bind-public-gateway` naming `2001:db8::7`; nothing is sent until the verb;
  Cancel or Escape closes it and returns the focus to Save. Choosing All on that machine asks the
  same. A choice of localhost alone or of a private-only interface saves at once. Only a changed
  Bind or Port asks (brief 133, 133.26): a Save that leaves the address alone sends at once, even on
  a public address.
- **BC.9** After a 204 the section reads `/api/settings` again and says
  `settings-gateway-bind-saved-restarting` (unit `active`, `activating` or `reloading`) or
  `settings-gateway-bind-saved-stopped`, args port and choice words, in its `role="status"` line.
- **BC.10** Refusals (422, under the field, focus on the marked control): `bind-interface-unknown`
  `[name]` `api-bind-interface-unknown` and `bind-no-address` `api-bind-no-address` mark the choice
  (the first ticked box, else the All radio) and re-read the interface list;
  `bind-loopback-interface` and `bind-invalid` their `api-` texts on the choice;
  `node-listen-invalid` `settings-port-out-of-range`, `node-port-in-engine-range` its `api-` text,
  `node-listen-unavailable` `settings-bind-unavailable` with the port the page sent, `bff-port-in-use`,
  `address-in-use` as today: on the port input. A 409 `node-setting-changed` reads again and shows
  the Clash line with the fresh "port N on choice" and Use this value (55 NS4c.9, value text from
  2.5's words).
- **BC.11** Interface read failed (503): `bind-read-failed` and the button `bind-read-again` show;
  the saved choice's names show ticked; Save works. The button reads again and, on success, the rows
  appear and the focus goes to the first enabled checkbox, else the All radio.
- **BC.12** Settings > Gateway's Client base URL shows `urls[0]` of the `gateway.listen` row, except
  for `bind: "all"`, which keeps today's page-host rule (`clientUrl`); an empty `urls` shows no URL
  and no Copy (architecture (4)).

## 4. Slice 66b: the Web UI section (criteria BW)

The Web UI section (`settings-web`) takes the same control and Port field; its Save stays "Move web
UI…" and always asks (brief 57), its question and warnings reworded for a choice.

- **BW.1** The section renders like BC.1 to BC.5 from the `web.listen` row, intro
  `settings-web-intro` (reworded), Save `settings-web-save` (kept).
- **BW.2** Save on a dirty section that passes 2.2 opens the group: question
  `settings-web-move-bind-question` (args port, choice words); verbs `settings-web-move-confirm`
  (kept, `.primary`) and `confirm-cancel`; focus on Cancel. The old `settings-web-move-question` and
  `-plain` keys are retired.
- **BW.3** Notices as 2.5: public `bind-public-web` (eno1 ticked: names `2001:db8::7`); local when
  the page's host is not loopback and the choice is localhost alone (`settings-web-move-local`,
  `{0}` `bind-localhost`, the command `settings-web-moved-bind-command` with the saved bind written
  without spaces (`localhost,eno1`, a shell word) and the saved port); network
  `settings-web-move-bind-network` when the saved choice is localhost alone, the new one is not, and
  no public Notice shows. Each listed in the group's `aria-describedby`.
- **BW.4** Move sends one PUT `{value: {bind, port}, expected: row.revision}`; a 200 `{url}` hands
  the app the answer's url and the way back, the saved bind and port, which the Moved panel prints as
  `settings-web-moved-bind-command` (two arguments; the literal template
  `settings-web-moved-command` stays for a row whose saved value was a `legacy` literal).
- **BW.5** A 204 reads again and says `settings-web-bind-unchanged` (port, choice words), focus back
  on Save.
- **BW.6** Refusals as BC.10, `field` `web.listen`; the group closes before the error renders.
- **BW.7** A `legacy` row (`bind: null, legacy: "127.0.0.1:23601", port: 23601`): no mode chosen, the
  Notice `settings-bind-legacy` with `bff.ini` and the literal, port 23601; Save with no mode shows
  `bind-error-choose` on the All radio.

## 5. Slice 66c: the instance page's Address section and the address links (criteria BI)

`InstanceAddress` drops the Host text field and its hint (`instance-address-host`,
`instance-address-host-hint` retired) for the Bind choice, its Port becomes a Default box with the box
`instance-port-dynamic` "Dynamic". It reads the interface list itself. Its section keeps its place
(after the instance profile section), its heading `instance-address-title`, its Save
`instance-address-save`.

- **BI.1** From a row `{bind: "localhost", port: 8600, dynamicPort: true}`: Only these, localhost
  ticked, Dynamic ticked, the port input `disabled` showing `8600`; the reach line
  `instance-address-local`. The Port field is a `fieldset` named `instance-address-port` holding the
  box `Dynamic` and the input (`getByRole('group', { name: 'Port' })`).
- **BI.2** Unticking Dynamic enables the input at `8600`; ticking it back disables it and shows the
  row's port again. Dynamic alone changed is dirty.
- **BI.3** Body: Dynamic ticked sends `{bind, port: null, dynamicPort: true}`; unticked
  `{bind, port: <number>, dynamicPort: false}` to `PUT /api/instances/<id>/address`. Never
  `hostname`.
- **BI.4** Stopped instance (`inactive` or `failed`), a private choice: Save writes at once; after the
  2xx the page reads its list again and the status says `instance-bind-saved` with the re-read port
  and the choice words (a drawn port is shown once known; a failed re-read says
  `instance-bind-saved-noport`).
- **BI.5** Running instance (`active`), the choice or the typed port changed, or Dynamic newly
  ticked: Save opens the group, question `instance-bind-restart-question` (the instance's display
  name), verbs `instance-bind-restart-confirm` "Save and restart" (`.primary`) and `confirm-cancel`,
  focus on Cancel; nothing sent until the verb. Unticking Dynamic alone (the port kept) saves at once.
- **BI.6** "Save and restart": one PUT; a 2xx whose `running` contains this id runs the page's head
  Restart once (the same request and feedback as clicking it: `POST /api/instances/<id>/restart`, `run.ts` `sendAction`,
  the head's status `run-restarting`), and the section's status says
  `instance-bind-saved-restarting` (port, choice). A 2xx whose `running` does not contain it sends no
  restart and says `instance-bind-saved-same`. The group closes before the status renders; the focus
  returns to Save.
- **BI.7** A stopped-at-click instance whose 2xx `running` contains it (it started meanwhile): no
  restart is sent; status `instance-bind-saved-restart`, which a later head Start, Stop or Restart
  ends (56 RO.14). A 2xx whose `notConverged` names this instance: no restart, `save-saved-unfit`
  (brief 30).
- **BI.8** Public: a choice with a public address asks first whatever the state, the group carrying
  `bind-public-instance` (and, running, the restart question and verb; stopped,
  `bind-public-question` and `bind-confirm-save`).
- **BI.9** Refusals: the four `bind-*` keys as BC.10 on the choice (re-read the list for unknown and
  no-address); `invalid-port` `field-error-port`, `address-in-use`, `gateway-port-in-use`,
  `bff-port-in-use` their texts on the port input; `no-free-port` `[first, last]`
  `instance-bind-no-free-port` and `engine-ports-invalid` its `api-` text on the Dynamic box (the box
  takes the focus and the marks, `fe/DESIGN.md` Field, ruling of 2026-12-11); `stale-revision` the
  section alert `save-rebased`, the page re-reads, the edits kept; `client-no-instance`, 401, 403, 503,
  504, 502 as today.
- **BI.10** A row with `bind: ""` and `hostname: "0.0.0.0"`: no mode, the Notice
  `instance-bind-legacy` naming `0.0.0.0`; with `hostname: null`: `instance-bind-from-profile`.
- **BI.11** The address link (instance header `AddressLine` and the Overview tile) reads the row's
  `bind` and `urls` (P2): `all` gives `http://<page host>:<port>/` (today's wildcard rule); otherwise,
  the page on loopback takes `urls[0]`; elsewhere the first url whose host is not loopback; none (a
  localhost-only bind seen from elsewhere) the sentence `instance-address-local`; an interface bind
  with an empty `urls` the sentence `instance-address-none`. A row with `bind: ""` keeps today's
  `addressOf(hostname, port)`.
- **BI.12** Interface read failed on the instance page: as BC.11, ids under the section's.

## 6. Strings (`fe/src/strings/en_US.json`)

New:

| Key | English |
| --- | --- |
| `bind-legend` | Listens on |
| `bind-all` | All interfaces |
| `bind-all-hint` | Every address of this machine, IPv4 and IPv6, including ones it gets later. |
| `bind-some` | Only these |
| `bind-localhost` | localhost |
| `bind-address-public` | {0} (public) |
| `bind-iface-down` | down |
| `bind-iface-no-address` | no address now |
| `bind-iface-missing` | not on this machine now |
| `bind-reach-network` | Reachable from other machines, over plain HTTP: what is sent to it crosses the network unencrypted. |
| `bind-reading` | Reading the interfaces… |
| `bind-none-found` | This machine has no network interface besides loopback. |
| `bind-read-failed` | The interface list could not be read. The saved choice is shown, and saving still works. |
| `bind-read-again` | Read the interfaces again |
| `bind-words-all` | all interfaces |
| `bind-error-choose` | Choose All interfaces or Only these. |
| `bind-error-none` | Tick localhost or at least one interface, or choose All interfaces. |
| `bind-public-question` | Save this address? |
| `bind-confirm-save` | Save |
| `bind-public-web` | Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach the web UI over plain HTTP, and the password you sign in with crosses it unencrypted. |
| `bind-public-gateway` | Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach the gateway over plain HTTP, and the keys clients send cross it unencrypted. |
| `bind-public-instance` | Public address in this choice: {0}. Unless a firewall or router blocks it, anyone on the internet can reach this instance over plain HTTP, and it answers without a key unless its server profile sets one. |
| `api-bind-invalid` | The manager does not accept this choice: All interfaces alone, or localhost and interface names. |
| `api-bind-loopback-interface` | A loopback interface cannot be chosen by name. Tick localhost instead. |
| `api-bind-interface-unknown` | No interface named {0} is on this machine now. Untick it, or connect it again, then save. |
| `api-bind-no-address` | None of the chosen interfaces has an address right now, so the service would listen on nothing. Tick localhost or an interface with an address. |
| `settings-port` | Port |
| `settings-port-out-of-range` | Enter a port from 1024 to 65535. |
| `settings-bind-unavailable` | Nothing can listen on port {0} at one of the chosen addresses: another program holds it there. Pick another port. |
| `settings-bind-legacy` | {0} still holds the address {1}, written by an earlier version. Choose where it listens and save to replace it. |
| `settings-gateway-bind-saved-restarting` | Saved: the gateway is restarting to listen on port {0} on {1}. |
| `settings-gateway-bind-saved-stopped` | Saved: the gateway is not running; it listens on port {0} on {1} when it starts. |
| `settings-web-move-bind-question` | Move the web UI to port {0} on {1}? The web service restarts in a few seconds, this page stops answering, and you sign in again at its new address. |
| `settings-web-move-bind-network` | On {0} the web UI is open to the network over plain HTTP: the password you sign in with crosses it unencrypted. |
| `settings-web-bind-unchanged` | Saved: the web UI already listens on port {0} on {1}, so nothing restarts. |
| `settings-web-moved-bind-command` | pai node set web-listen --bind {0} --port {1} |
| `instance-port-dynamic` | Dynamic |
| `instance-bind-legacy` | Its address is still {0}, set by an earlier version. Choose where it listens and save to replace it. |
| `instance-bind-from-profile` | Its address comes from its server profile's Hostname. Choose where it listens and save to set it here. |
| `instance-bind-saved` | Saved: it listens on port {0} on {1}. |
| `instance-bind-saved-noport` | Saved: it listens on {0}. |
| `instance-bind-saved-restart` | Saved: restart it to listen on port {0} on {1}. |
| `instance-bind-saved-restarting` | Saved: it restarts to listen on port {0} on {1}. |
| `instance-bind-saved-same` | Saved: it already listens on port {0} on {1}, so nothing restarts. |
| `instance-bind-restart-question` | Save the new address and restart {0}? It stops answering while it starts again and reloads its models. |
| `instance-bind-restart-confirm` | Save and restart |
| `instance-bind-no-free-port` | Every port from {0} to {1}, the node's engine range, is taken, so no port could be drawn. Untick Dynamic and type a port, or widen the range on Settings > Network. |
| `instance-address-none` | It has no address right now: none of its interfaces has one. |

Reworded (key kept):

| Key | English |
| --- | --- |
| `settings-web-intro` | Where this web UI listens (Bind and Port in the [Bff] section of bff.ini). |
| `settings-gateway-intro` | Where the OpenAI-compatible gateway in front of the instances listens (Bind and Port in the [Gateway] section of gateway.ini). |
| `settings-web-move-local` | This browser is not on the server machine, and on {0} the web UI answers only there. Only a shell on the server can move it back: |

Retired once their slice lands (no other user; grep first): `settings-web-move-question`,
`settings-web-move-question-plain`, `settings-web-move-network`, `settings-gateway-saved-restarting`,
`settings-gateway-saved-stopped`, `settings-web-unchanged` (66b, 66a), `instance-address-host`,
`instance-address-host-hint`, `instance-address-saved`, `instance-address-saved-restart` (66c), and
`settings-address` once neither section uses it. `settings-error-empty` stays for the range section.

## 7. Accessibility (WCAG 2.2 AA)

- **Structure**: the choice is a `fieldset` named by its legend, the radios and checkboxes native, each
  in its own `label`; the list a `ul role="list"`; the row line is the checkbox's description, so the
  addresses and "(public)" are heard with it ([1.3.1 Info and
  Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships), [4.1.2 Name, Role,
  Value](https://www.w3.org/TR/WCAG22/#name-role-value)). "public" and "down" are words, not colour
  ([1.4.1 Use of Color](https://www.w3.org/TR/WCAG22/#use-of-color)).
- **Keyboard and focus order** (Settings section): All radio, Only these radio (arrows move between
  the two, native), each enabled checkbox in list order, Read the interfaces again (when shown), the
  port input (instance: Dynamic box, then the input when enabled), Save, then the confirm group
  (Cancel focused on open, the verb before it in DOM order), Sign in when shown ([2.4.3 Focus
  Order](https://www.w3.org/TR/WCAG22/#focus-order), [2.1.1
  Keyboard](https://www.w3.org/TR/WCAG22/#keyboard)). Choosing a radio or ticking a box writes nothing
  ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input)). Disabled checkboxes leave the Tab order.
- **Errors**: under the field, the focused control marked and described, the text says the next step
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)). The confirm before a public address or a
  restart is the error-prevention pattern of
  [3.3.4](https://www.w3.org/TR/WCAG22/#error-prevention-legal-financial-data), applied beyond its
  scope (preference).
- **Announcements**: the save outcomes in the section's `role="status"`, failures without a field in
  `role="alert"`; the reach line is not live (it is in the radios' description, heard on focus; a
  live line would talk at every tick) ([4.1.3 Status
  Messages](https://www.w3.org/TR/WCAG22/#status-messages)). The interface read's line is static
  text; Read again's result is said by the focus landing on the first row.
- **What a screen reader says**, e.g. on eno1: "eno1, checkbox, not checked, 192.168.50.210,
  2001:db8::7 (public)" inside the group "Listens on" (words vary by reader; not measured).
- **Size and reflow**: each radio and checkbox label at least 24 px high ([2.5.8 Target Size
  (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum)); no sideways scroll at 320 px with
  a 32-character interface name and an IPv6 address line, at 200 % text and with 1.4.12 spacing
  ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4 Resize
  Text](https://www.w3.org/TR/WCAG22/#resize-text), [1.4.12 Text
  Spacing](https://www.w3.org/TR/WCAG22/#text-spacing)); the confirm group's buttons not under a
  sticky bar when focused ([2.4.11 Focus Not Obscured
  (Minimum)](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).
- **Label in name**: Read the interfaces again's visible text is its whole name ([2.5.3 Label in
  Name](https://www.w3.org/TR/WCAG22/#label-in-name)).

## 8. Tests and the UX check (for the tester and the coder)

- `fe/src/test/bff.ts` gains an interfaces fixture matching BL5's (eno1, wlan0, plus `lo` with
  `loopback: true`, 127.0.0.1 and ::1) and the P1/P2 row fields.
- `fe/ux/check.js` gains states: Network with the lists (gateway Only these with eno1 ticked, Web UI
  All), the gateway's public confirm open, the Web UI's confirm open with the public Notice, the
  instance Address section running with the restart confirm open, a 32-character interface name; at
  1280 and 320 px, light and dark. The UX stub answers `/api/node/interfaces`.
- Tests that list the Network page's controls in order, or read `settings-address` / the Default box
  of the two address sections, change (55 NS4c.*, 57 WA.*, 64 LO.7 to LO.9): name them in the red run.

## 9. Out of scope

- The server profile page's Hostname and Port rows and the server document's `interfaces` (the
  architecture leaves them to a later brief; a server profile's host is now only a fallback).
- BL7's "moved" line (a running instance bound to an address that has gone).
- Reordering the names (the order is the list's), IPv6 link-local addresses, a zone index.
- Polling the interface list; a public warning while the list is unread (2.3).
- The Overview's other tile facts; the New instance form (a create with no address already gets
  localhost and Dynamic from the manager).

## 10. Questions for the user (recommended option first; the designer's default while away)

- **Q1 The control's shape.** (a) Two radios, All interfaces and Only these, with the checkbox list
  under Only these (recommended: "all" excludes the rest, which a radio says by its role). (b) One
  checkbox list whose first box, All interfaces, unticks and disables the others.
- **Q2 Ticking Dynamic on a running instance.** (a) Ask the restart question, then restart only if
  the manager says the port moved (recommended: it never sits on two addresses, and a kept port does
  not unload the models). (b) Never ask for Dynamic alone; show "restart it to apply" if it moved.
- **Q3 The gateway's save.** (a) Asks only for a public address (recommended: it holds no
  conversations, and its save restarted it without asking until now). (b) Asks before every save that
  restarts a running gateway, as the instance does.
- **Q4 The order of the names.** (a) localhost first, then the list's order (recommended: no reorder
  controls; the order only picks the first link). (b) The order ticked.
- **Q5 An interface that is down or has no address.** (a) Offered and tickable, its line saying so
  (recommended: a laptop's Wi-Fi may be down now; the manager refuses only a choice with no address at
  all). (b) Shown disabled.
