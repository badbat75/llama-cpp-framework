# Brief 78: the Gateway entry moves under the node's name (slice GN)

The user (2026-12-13, questionnaire): "the Gateway menu must appear under the node where it is
installed". Chosen: a Gateway link under the node's name in the side menu's Nodes group, shown only on a
node that has a gateway installed; it opens the same Settings > Gateway page; Settings keeps Network and
System only. Criteria `78 GN.n` (`grep -rn "GN\." fe/src fe/ux` finds nothing, 2026-12-13).

Today (`fe/src/App.tsx`): the Nodes group's `NavHost` is one `li` holding the node link
(`a#nav-host`, `#/node`) and, when the node has instances, a `ul[aria-labelledby="nav-host"]` of one
link per instance (briefs 20, 34). Gateway is the third entry of the Settings list (`nav-settings-gateway`,
`waypoints`, `#/settings/gateway`), shown by `gatewayShown` (brief 62: read once per session from
`GET /api/gateway/enabled`; absent while pending and on `installed: false`; present when the read fails).

Brief 77 (GQ7c) changes the body of the same page, not its menu entry: no conflict. No new API.

Grounded in: brief 62 (every read rule below is its GE.1 to GE.5, kept as they are), brief 64 LO
(the node page's Gateway row, unchanged), `fe/DESIGN.md` 4 (the nav). `pai node` prints the gateway
under the node's facts too (`node-gateway-not-installed`): the web now agrees on the association (the
gateway is the node's), and still differs on purpose in listing only what the node has.

## 1. Decisions

1. **The line is the first item of the node's nested list, above the instances.** The gateway is a
   service of the node as a whole, the instances are its engines. First place means a fixed position
   directly under the node's name however many instances there are (with 20, a last place would sit
   below the fold of the menu and move each time an instance is added); the node page lists the gateway
   in the same order (before the engines). Preference, not a standard.
2. **Same look as an instance line**: the nested list's indent and rule, the narrower link padding
   (`.nav ul[aria-labelledby='nav-host'] a`), the `waypoints` icon it has today (a gateway routes to
   instances: not the instances' `box`), one line with an ellipsis. Its label is "Gateway" (the same
   word as the page's heading and the node page's row; the node is named by the list above it).
3. **The route stays `#/settings/gateway` in this slice.** The user asked for the menu; moving the
   page's address touches about 60 places in the tests and the UX check (`SettingsGateway*.test.tsx`,
   `check.js`) for a URL nobody sees in the menu. When the hub (several nodes, `#/nodes/<node>`) lands,
   the page must become `#/nodes/<node>/gateway` anyway (one gateway per node); do the one move then:
   `#/node/gateway` for the local node, with `#/settings/gateway` kept as an address that rewrites in
   place to it (as `#/logs` does) so bookmarks survive. Recommended; Question 1.
4. **`aria-current` of the line only.** On `#/settings/gateway` the Gateway line carries
   `aria-current="page"` and the node link carries nothing (the instance page does the same: its line is
   current, the node's is not; the node link is current only on `#/node`). No `aria-current="true"` on
   the node link: that value is for an entry whose list the page belongs to, and the node page is not
   the gateway page's list.
5. **Read rules unchanged.** One `GET /api/gateway/enabled` per session, hidden while pending, hidden on
   `installed: false`, shown on a failed read (brief 62 decisions 1 to 4 and 6). A stale line still leads
   to the page's own not-installed view (decision 5 of brief 62).
6. **The Settings page and Network keep what brief 62 set** (Network drops its gateway section when not
   installed, GE.7). Nothing in Settings changes but the entry leaving its list.

## 2. Criteria

- **GN.1 Place.** When the gateway is shown (installed, or the read failed: GE.2), the node's nested
  `ul[aria-labelledby="nav-host"]` holds, as its first `li`, one link `a[href="#/settings/gateway"]`
  named "Gateway", before the instance links. The nested `ul` is rendered when the Gateway line is shown
  or the node has an instance (today: instances only); with neither, it is absent as today. The line
  sits in the same `li` as the node link (the node's `li`), not in a list of its own.
- **GN.2 Hidden means absent.** While the read is pending, and when it answered `installed: false`, the
  line is not in the DOM (no `hidden`, no `display: none`, no `aria-hidden`); a node with no instance
  then has no nested list, as today. A reply for a session no longer current is ignored (GE.2).
- **GN.3 Look.** The link has an `aria-hidden` `waypoints` icon then the text "Gateway" on one line,
  with the instance links' padding and indent; the pill's height equals an instance link's (measure both
  at 1280 and 320 px in the UX check, within 1 px). No new size, token or class is needed: the guard
  `HearthTokens.test.ts` H1a.12 is untouched.
- **GN.4 Settings leaves it out.** `ul[aria-labelledby="nav-settings"]` holds two `li`, Network then
  System, always (`nav-settings` label stays). Their order, icons and `aria-current` are as today
  (36 NS3b.1, amended: two entries, not three).
- **GN.5 Current page.** At `#/settings/gateway` with the line shown, the line has
  `aria-current="page"`, and exactly one nav link has `aria-current`. With the line absent (not
  installed), no nav link has it, and the page keeps its not-installed view (36 NS3b.9, 62 GE.6).
  Neither the node link nor a Settings link is current there.
- **GN.6 Reads.** GE.1 holds as written: one gateway read per session, none on a page change, none on
  opening Settings or the Gateway page, a new one after sign-out and sign-in; it never signs out, never
  moves focus.
- **GN.7 Keyboard and screen reader.** Tab order in the Nodes group: the node link, Gateway, each
  instance link in the list's order, then the Profiles group
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The nested list is a list named by the node
  link (`aria-labelledby="nav-host"`): a screen reader says the list with the node's name, its count
  including the Gateway line, and the line as "Gateway, link"
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). The line appearing after sign-in is not
  announced and moves no focus (not a result of the user's action; the nav is not a live region). The
  link's visible text is its whole name ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)). The
  current line is told by `aria-current` and a style that is not colour alone (the nav's current-entry
  style, [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color), as every nav link already does).
- **GN.8 Narrow widths.** The menu opened from the Menu button below 960 px is the same `nav`: GN.1
  to GN.7 hold there; an entry appearing while the menu is open moves no focus and does not close it.
  Target size of the line at least 24 by 24 CSS px
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)): it has an instance link's height. At
  200 % text and 320 px the label may not overflow sideways (1.4.10, 1.4.4: the UX check's sideways
  scroll pass).
- **GN.9 Several nodes (not built, a rule for its slice).** Each node's `li` holds its own Gateway line
  as its first nested item, read from that node's own gateway state; the nested lists' ids must then be
  unique per node (today the fixed `nav-host`). Nothing of it is built now.
- **GN.10 Strings.** Removed: `nav-settings-gateway`. Added, in the nav's block next to `nav-this-node`:
  `"nav-node-gateway": "Gateway"`. The page's heading `settings-gateway-title` is unchanged. A new key
  rather than a reused one, because the old name says Settings and the strings lint should show no
  key whose name lies. No em-dashes.

## 3. Tests that change (for the tester)

The Gateway link moves from after System to directly after the node link, before the instance links.
Every test that lists the nav's links in order and every test that names `nav-settings-gateway` changes
the key to `nav-node-gateway` and the position:

- `fe/src/SettingsGatewayMenu62.test.tsx` (the whole file: its `GATEWAY_LINK`, its two-`li` and
  three-`li` assertions become the nested list's; GE.6's `a[href="#/settings/gateway"]` stays, now
  inside `#nav-host`'s `li`).
- `fe/src/SettingsSystemGateway36b.test.tsx` NS3b.1 (line 189: two `li` in Settings, Network then
  System; the Gateway row of its table at line 74 moves out), and its `GATEWAY` deep-link tests, which
  stay as they are.
- Order-listing tests: `App.test.tsx` (92, 108), `HearthNav.test.tsx` (93, 111), `ProfilesNav.test.tsx`
  (52, 255, 302, 351), `NodeNav.test.tsx` (475 to 681), `NodesMenu1.test.tsx` (410 to 681),
  `NodesMenu2.test.tsx` (257, 411 to 477), `ModelProfiles.test.tsx` (496 to 790), `InstancePage.test.tsx`
  (1127, 1268, 1292), and `HearthIcons.test.tsx` (it lists the nav icons): each waits for the Gateway
  link (`findByRole('link', {name: Gateway})`) before reading the order and expects the new order:
  Overview, node, Gateway, instances, Instance profiles, Server profiles, Model profiles, Network, System,
  Logs, About.
- Instance-count tests of the nested list (`NodesMenu1`, `NodeNav`): the nested `ul` now also exists on
  a node with no instance while the gateway is shown; add one test for it (GN.1) and one for its
  absence on `installed: false` with no instance (GN.2).
- New: GN.5 (one `aria-current`, the line's, at the page; none when absent), GN.7 (the nested list's
  accessible name and item count with and without the line).

Guards, green before the slice: the hash `#/settings/gateway` still renders the page; the `/` and
`#/settings/gateways` not-found tests (36b line 244) stay.

## 4. UX check (`fe/ux/check.js`)

- Change `nav-no-gateway-menu` (line 2978): the Settings list count 2 stays; its
  `nav a[href="#/settings/gateway"]` absence stays; add `#nav ul[aria-labelledby="nav-host"]` absent when
  the stub has no instance, or no `a[href="#/settings/gateway"]` in it when it has.
- Add `nav-gateway-under-node` at `#/settings/gateway` (stub default, gateway installed, `NAV_HOST`):
  `${NAV_HOST} li:first-child > a[href="#/settings/gateway"]` text "Gateway", count 1;
  `nav a[aria-current="page"][href="#/settings/gateway"]` count 1; `nav a#nav-host[aria-current]`
  absent; `ul[aria-labelledby="nav-settings"] a` count 2. Add a `menu: true` variant
  (`nav-gateway-under-node-menu`) for the 320 px menu. Both run the usual sideways-scroll and axe passes
  in the three browsers, light and dark.
- Existing states that count the instance links by `${NAV_HOST} a[href^="#/instances/"]` (line 308) are
  unaffected; those that count `${NAV_HOST} a` or `li` (check by grep at the slice) gain the one line.
- Screenshots to look at in the review: the nav at 1280 and 320 px with the gateway shown, with 0, 1 and
  many instances.

## 5. Out of scope

- The route's move to `#/node/gateway` or `#/nodes/<node>/gateway` (decision 3), and the page's heading
  or breadcrumb naming the node (with one node it adds a word nobody needs; the hub slice adds "On
  <node>" under the heading).
- A live nav update when the package is installed or removed (brief 62 decision 4).
- A Gateway link on the Overview tile or elsewhere; changing the node page's Gateway row.
- The page's body (brief 77).

## 6. Questions for the user

1. When the hub of several nodes is built, move the page's address to `#/nodes/<node>/gateway` (with
   `#/settings/gateway` kept as a redirect), as decision 3 says? Recommended: yes, then, not now. The
   alternative, moving it now to `#/node/gateway`, costs about 60 test and UX-check edits for no visible
   change.
2. Gateway above the instances (recommended, decision 1) or below them?
