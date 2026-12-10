# Brief 62: the Settings menu shows Gateway only on a node that has one (step 13f, slice GE)

The user (2026-12-10): the Settings menu's Gateway entry is hidden while the node has no gateway.
Today the entry always shows (`fe/src/App.tsx`, the `ul[aria-labelledby="nav-settings"]`, around
line 700) and leads to the not-installed view of `fe/src/SettingsGateway.tsx`. The gateway ships only
on Linux (`private-ai-framework-gateway`, a package of its own); Windows has no gateway package (GW8
planned), so on every Windows node the entry leads to a page that can only say "not installed".

Test ids are `62 GE.n` (the bare `62` and `62a` are brief 02's, cited in `App.tsx`).

Grounded in:
- `GET /api/gateway/enabled` (`crates/bff/src/node.rs` `gateway_enabled_read`, GL1): 200
  `{installed, enabled, state}` read through the manager as the signed-in user; a gateway the manager
  says is not installed is `installed: false`, not an error; 403 `session-not-administrator` (the
  session ended), 503 `client-unavailable`, 502 `client-other`, 401 `session-required`. It is a poll:
  it leaves the session's idle deadline where it was (`Sessions::peeked`). `GET /api/settings`
  carries the same `gateway` object but moves the idle deadline and returns every setting: the nav
  does not need it.
- The nav already reads one fact once per session: the host's name, `GET /api/version`, in
  `App.tsx` (the `hostFor` effect, 13 N.3): read when a session starts, not on a page change, again
  after a sign-out and sign-in, and a reply of any kind signs nobody out.
- `pai` (`crates/core/strings/cli.toml` `node-gateway-not-installed`, `gateway-not-installed`):
  `pai node` prints the gateway as "not installed" and `pai gateway on|off` refuses. Different on
  purpose: a command line has a fixed command set and a status line to fill, while the web's menu
  lists only what the node has, so a Windows administrator is not sent to a page with nothing to do.

No new API, no new string.

## 1. Decisions

1. **Read once per session, with `GET /api/gateway/enabled`, not on each open of Settings.** The nav
   is on screen on every page, so "on each open of Settings" has no moment to hang on; a package
   install or removal is rare and done at a shell (see 4). The poll route, not `GET /api/settings`:
   it answers only the unit, and it does not keep an idle tab signed in.
2. **Hidden while the read is pending.** On a node with a gateway the entry appears a moment after
   sign-in, below System and above About; on a node without one nothing moves. The other way round
   (shown, then removed) would make a link vanish under a pointer already on its way to it, or to
   About below it (preference: a link that appears is safer than one that goes).
3. **Shown when the read fails** (any status other than 200, a body without a boolean `installed`,
   a network error). Hiding a gateway the node has because one read failed would remove the only way
   to its page; the page then shows its own error and Read again. This is today's behaviour, kept
   for the case where the nav does not know.
4. **No live update: a reload or the next sign-in shows a change.** Installing or removing the
   package is done as root at a shell, never from the web UI; the administrator who did it reloads.
   The Gateway page keeps its own not-installed view when it sees the gateway gone (58 GS.8,
   59 GL.9), so a stale entry still leads somewhere true. Letting that page tell the nav is more
   wiring for a rare event (preference; a later slice if the user asks).
5. **`#/settings/gateway` keeps its not-installed view.** A bookmark or a link from elsewhere still
   says why there is nothing there, rather than the not-found page.
6. **Settings > Network drops its gateway section when the gateway is not installed**, the same rule
   as the menu: a section whose only content is "not installed" is a dead end on every Windows node.
   The page then has two sections, the web UI's address and the instances' port range. The Network
   page uses its own read (`settingsIn`'s `gatewayInstalled`, from its `GET /api/settings`), not the
   nav's.

## 2. Criteria

- **GE.1 One read per session.** With a session (the app loaded signed in, a sign-in, a page
  dialog's sign-in as another user), the app sends one `GET /api/gateway/enabled` for the nav,
  following the host read's rule (13 N.3): none while the session is read or signed out, none on a
  page change or on opening any Settings page, none again for the same session; a sign-out then a
  sign-in, as the same user or not, reads again. The read never signs out and moves no focus, whatever
  it answers (a 401 or 403 is left to the next page read, as the host read does).
- **GE.2 Shown or hidden.** The Gateway `li` is rendered when the read answered 200 with
  `installed: true`, or when it failed (GE decision 3). It is not rendered while the read is pending
  and when it answered 200 with `installed: false`. A reply for a session that is no longer the
  current one is ignored (the host read's `hostNow` guard).
- **GE.3 Hidden means absent.** The hidden entry is not in the DOM (no `hidden`, no `display: none`,
  no `aria-hidden`): the Settings list holds two `li`, Network then System, and nothing else changes in
  the nav. The Settings label stays (the group still has two entries). Order and icons of the entries
  shown are as today (36 NS3b.1).
- **GE.4 Keyboard and screen reader.** Without the entry, Tab goes Network, System, About; with it,
  Network, System, Gateway, About as today
  ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)). The list's item count announced
  ("list, 2 items") follows from the markup
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). The entry appearing is not
  announced: it is not the result of the user's action, and the nav is not a live region. The
  other entries keep their relative order, which
  [3.2.3 Consistent Navigation](https://www.w3.org/TR/WCAG22/#consistent-navigation) allows
  ("same relative order" glossary note: items inserted or removed keep it).
- **GE.5 The menu at narrow widths.** The menu opened from the Menu button below 960 px is the same
  `nav`, so GE.2 to GE.4 hold there too; an entry appearing while the menu is open moves no focus and
  does not close it.
- **GE.6 Current page.** At `#/settings/gateway` with the entry hidden, the page renders as today
  (the not-installed view, 36 NS3b.9) and no nav link carries `aria-current`. With the entry shown,
  it carries `aria-current="page"` there as today.
- **GE.7 Settings > Network.** When its read says `gateway.installed` is `false`, the page has no
  gateway section at all: no `h2` "Gateway", no intro, no not-installed paragraph. The page's `h2`s
  are "Web UI" then "Instances" (the existing titles, `settings-web-title`, `settings-instances-title`).
  With the gateway installed, nothing changes. This replaces 36 NS3.10.
- **GE.8 Strings.** None added or removed: `settings-gateway-not-installed` stays, used by the
  Gateway page.

## 3. Tests that change (for the tester)

- `fe/src/SettingsSystemGateway36b.test.tsx` NS3b.1 (three `li`): it must wait for the entry, since
  the default fake answers `installed: true` only after the read. New tests: two `li` on
  `installed: false`, on a pending read (an answer held), and three on a 503 and on a malformed body;
  one read per session (count the requests over a page change and a second Settings page); a new
  read after sign-out and sign-in.
- Every test that lists the nav's links in order, which today reads Gateway synchronously after the
  page settles: `App.test.tsx` (106, 139, 352), `HearthNav.test.tsx` (109), `HearthIcons.test.tsx`
  (412), `ProfilesNav.test.tsx` (52), `NodeNav.test.tsx` (487, 624, 670), `NodesMenu1.test.tsx`
  (421, 636, 654, 670), `NodesMenu2.test.tsx` (428, 470), `ModelProfiles.test.tsx` (507, 535, 782)
  and the `ModelProfilesFilter`, `ModelProfileContent`, `InstancePage`, `InstanceProfiles1`,
  `ServerProfiles1`, `NodeLink34` files that name `#/settings/gateway`: each waits for the Gateway
  entry (`findByRole('link', {name: Gateway})`) before reading the order, the order itself unchanged.
  Tests that count `fetch` calls on arrival gain the one nav read.
- `fe/src/SettingsNetwork36.test.tsx` NS3.10 becomes GE.7 (no section). Check
  `SettingsNetworkSave55.test.tsx` and `SettingsWebMove57.test.tsx` for a count of three sections.
- `fe/src/test/bff.ts` already answers `GET /api/gateway/enabled` with the settings' `gateway`
  (default `installed: true`); the coder of brief 61 is editing that file now, so the tester adds to it
  only after that slice lands.

## 4. UX check (`fe/ux/check.js`)

- `settings-network-no-gateway`: `main h2` count 2 (was 3), `main fieldset` 2, and
  `settings-gateway-not-installed` absent from `main`; add: no `nav a[href="#/settings/gateway"]`.
- `settings-gateway-no-gateway` (the deep link): unchanged, plus no `nav a[href="#/settings/gateway"]`
  and no `nav [aria-current]`.
- A new state `nav-no-gateway-menu`: `settings=nogateway`, `menu: true` (the Menu button clicked
  below 960 px, as the existing menu states do), at `#/settings/network`: `ul[aria-labelledby="nav-settings"] a`
  count 2, no `nav a[href="#/settings/gateway"]`; the check's usual sideways-scroll and axe passes.
- Every other state keeps the Gateway entry: the stub answers `installed: true` by default.

## 5. Out of scope

- Updating the nav without a reload when the package is installed or removed (decision 4).
- Hiding the gateway from the Overview or the node page (neither shows it today).
- The Windows gateway package (GW8) and any director view of several nodes' gateways.
