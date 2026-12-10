# Brief 64: two small leftovers, the node page's Gateway row and the Web UI section's polish (step 13f, slices LO1 to LO3)

Both come from earlier design reviews and are listed in `PLAN.md` 13f:

- A. After brief 62 (GE) hid the Settings menu's Gateway entry on a node without a gateway, nothing in
  the web UI says the gateway is absent unless the user types `#/settings/gateway`. The designer's
  advice, recorded in 13f: the node page's facts gain a "Gateway" row.
- B. Brief 57's reviews left, on Settings > Network's Web UI section and the Moved panel: the loopback
  note still showing while the confirm warns that the typed address is open to the network; the way-back
  command breaking at its hyphen at 320 px; no Copy for the url and the command; the UX stub's 204
  example (a grep of `PLAN.md` for "57" finds these four and no other; NS4c's own leftover, "the loopback
  note under the field still describes the saved value after a refusal", is the same defect and is closed
  by the same criterion, LO.7).

Slices: **LO1** (A: LO.1 to LO.6), **LO2** (B, the section and the command: LO.7 to LO.10), **LO3** (B,
Copy: LO.11 to LO.14). They touch different files and can run in any order; LO3 after LO2 is easier,
since both edit the Moved panel.

## A. The node page's Gateway row

### What exists

- `GET /api/gateway/enabled` answers 200 `{"installed": bool, "enabled": bool, "state": "<state>"}`
  through `Sessions::peeked`, a read that leaves the idle deadline (brief 59 GL1, `crates/bff/README.md`);
  `installed` is always false on Windows until GW8. 401 `session-required`, 403 ending the session, 503
  and 504 as every manager read.
- The shell reads it once per session (`fe/src/App.tsx` `readGatewayInstalled`, brief 62 GE.1) and keeps
  only a boolean "show the entry", true on any failure (62 decision 3).
- `pai node show` prints `gateway: installed, enabled, state active` (`crates/cli/src/cli.rs`
  `run_node_show`, `cli.toml` `node-show-gateway`): all three facts.
- The node page (`fe/src/NodePage.tsx`) reads `GET /api/node` at every arrival and on Read again, and
  `GET /api/node/devices` only when the node reply carries no live memory; its host list is Host, Operating
  system, Kernel, Private AI Framework (`node-host`, `system-os`, `system-kernel`, `app-name`).

### Decisions

1. **The node page reads `GET /api/gateway/enabled` itself**, at every arrival and every Read again, in
   parallel with `GET /api/node`. It does not reuse the shell's value: that value collapses a failure into
   "show", so it cannot tell "not installed" from "could not be read", carries no state, and is read once
   per session, while the node page's rule is a fresh read at every arrival (its header: an upgrade does
   not restart the web service, and a package installed or removed must show at the next visit). The cost
   is one more manager read per visit, bounded like every `GET`, and it does not renew the session.
2. **Installed: the state word with its shape** ("Running", "Stopped", "Failed", "Starting", "Stopping",
   "Unknown (x)"), the same `StateShape` and `stateLabel` the instance tiles and Settings > Gateway use,
   so one word means one thing everywhere (`fe/DESIGN.md` 7). Not the enabled flag: the page states what
   runs now; whether it starts with the system is the Switch's fact on Settings > Gateway, one click away
   in the nav. This differs from `pai node show` on purpose (a line printed once has room for three
   facts; a fact sheet row reads best as one).
3. **Not installed: "Not installed"**, a muted word in the value cell like the page's other absent values
   (`node-driver-none`, `about-backends-none`). **No link in either case**: the row is a fact, not a
   control, and the nav already reaches Settings > Gateway in one click when the gateway exists. On
   Windows the row reads "Not installed" until GW8 ships a gateway there, which is true.
4. **A failed read: "Could not be read"**, muted, never an alert (nobody acted, as the page's other read
   failures, 13 N.10). The gateway read never signs anybody out and moves no focus: the page's own
   `GET /api/node` owns the session's answers (as the shell's gateway read leaves them, 62 GE.1).
5. **Place: the last row of the host list**, after Private AI Framework: the gateway is a framework
   component, and the row is then copied by Copy this page with the other facts ("Gateway: Stopped").
6. **One render**: the page leaves its skeleton when `GET /api/node` (and the devices read when it runs)
   and the gateway read have all answered, so the row never pops in under the reader's eye. The skeleton
   keeps its 6 lines.

### Criteria (slice LO1)

**64 LO.1 The read.** At every arrival on `#/node` the page sends `GET /api/gateway/enabled` once, in
parallel with `GET /api/node` (both sent before either answers), and once more at each Read again, with
the reread of `/api/node`. The tab's-return re-read of the live memory (52.10) sends none. It never sends
it while a read of its own is in flight.

**64 LO.2 The row, installed.** A 200 with `installed: true` and a string `state` adds, as the last
`dt`/`dd` pair of the host list (`dl.assets`, the first on the page), `dt` `node-gateway` and a `dd`
holding the state's `StateShape` then `stateLabel(state)` (for `active` "Running", `inactive` "Stopped",
`failed` "Failed", any other word as `stateLabel` gives it). No link, no button in the row.

**64 LO.3 The row, not installed.** A 200 with `installed: false` gives `dd.muted` with
`node-gateway-not-installed` and nothing else.

**64 LO.4 The row, a failed read.** Any other answer (a status other than 200, a body without a boolean
`installed` or, when installed, without a string `state`, a body that is not JSON, no answer or the
request's time limit) gives `dd.muted` with `node-gateway-failed`. A 401 or 403 from this read signs
nobody out and moves no focus (the page's `/api/node` read alone does). On Read again, a failed gateway
read keeps the row the page last showed (the page's rule for a reread, `read(true)`); the status line
`node-read-again-done` follows the `/api/node` read as today.

**64 LO.5 One render.** While the gateway read is pending the page shows its skeleton
(`node-loading`, `Lines n={6}`), even when `/api/node` has answered; once all reads have answered the page
renders whole. When `/api/node` fails (`node-failed`), the page shows its failure and Read again as
today, and no Gateway row (there is no host list).

**64 LO.6 Copy this page.** Copy this page writes the row as `Gateway: <word>` in its place after the
Private AI Framework line (PageCopy's `dt: dd` rule, nothing new in PageCopy).

Strings (new):

| Key | English |
| --- | --- |
| `node-gateway` | Gateway |
| `node-gateway-not-installed` | Not installed |
| `node-gateway-failed` | Could not be read |

Accessibility: the row is a `dt`/`dd` pair of the existing list, so a screen reader says "Gateway,
Stopped" in the list's reading order ([1.3.1 Info and Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships));
the shape is `aria-hidden` and the word carries the meaning, so colour and shape are never the only cue
([1.4.1 Use of Color](https://www.w3.org/TR/WCAG22/#use-of-color)); the muted words use the existing
`.muted` colour, which the UX check already holds to 4.5:1 in both themes
([1.4.3 Contrast (Minimum)](https://www.w3.org/TR/WCAG22/#contrast-minimum)). No new Tab stop, no live
region: the facts are read when the page renders, as the other rows.

Layout: nothing new in the sheet. The shape and the word sit on one line, the shape centred on the
word's line as on the instance tiles (the review measures within 1 px at 1280 and 320 px).

Tests that change (the tester greps for fetch mocks that fail on a URL they do not know): `NodePage.test.tsx`
(the host list's rows, the requests sent at arrival and Read again), `CopyFacts17f.test.tsx` (the node
page's copied text gains the Gateway line), `NodeLive52.test.tsx` and `NodeMemory24.test.tsx` (their lists
of requests and their mocks must answer `/api/gateway/enabled`), `U17aSkeletons.test.tsx` (the node page's
skeleton held by the new read), `NodeLink34.test.tsx` if its mock refuses the new URL. No change to
`App.tsx` or its gateway read.

UX check (`fe/ux/check.js`; the stub already answers `/api/gateway/enabled` from `settings=`, no stub
change): `node` gains an expect of the host list's last `dt` with `node-gateway` and its `dd` with
"Stopped" (`instance-state-inactive`; the stub's default gateway is installed and inactive); new
`node-no-gateway` (`session=admin&node=ok&settings=nogateway`: the `dd` with `node-gateway-not-installed`,
`dl.assets` count still 5); new `node-gateway-failed` (`session=admin&node=ok&settings=down`, which
answers 503 to the gateway read and leaves `/api/node` answering, `stub.py` ~1316: the `dd` with
`node-gateway-failed`).

## B. Settings > Network's Web UI section and the Moved panel

### What exists

- `fe/src/Settings.tsx` `Notes` shows `instance-address-local` ("Reachable only from the server machine
  itself.") whenever the row's saved `effective` is a loopback address, whatever the field holds. On the
  Network page each of the three sections renders it (`SettingsNetwork.tsx` ~718). So after the user types
  `0.0.0.0:23611` and opens the confirm, the section says at once "Reachable only from the server machine"
  (the saved value) and "At 0.0.0.0:23611 the web UI is open to the network" (the typed one); after a
  refusal the same note describes a value the field no longer holds.
- The Moved panel (`App.tsx` ~899) shows the link `#moved-link` and the command `#moved-command`
  (`settings-web-moved-command`, "pai node set web-listen {0}") in `code.mono.moved-wrap`
  (`overflow-wrap: anywhere`). At 320 px the line breaks after the hyphen of `web-listen`: the hyphen is a
  line-break opportunity of its own ([UAX #14](https://www.unicode.org/reports/tr14/), class HY), taken
  before `anywhere` is needed, so the reader sees `web-` / `listen` and may type a space. The confirm's
  Notice `settings-web-move-local` holds the same command inside its sentence and breaks the same way.
- Copy a value (`fe/DESIGN.md` 5.2; brief 60's `copyUrl` in `SettingsGateway.tsx` ~690 is the model):
  a 40 px `.ot-add` icon button after the value in a `.field-control`, a visually hidden name, an
  always-present `p[role="status"]`, the status emptied first on each press (`flushSync`), an epoch so a
  late answer sets nothing, and without `navigator.clipboard` or on a refusal the value's text selected
  and "Not copied: the ... is selected, copy it from there." Three copies of it exist (instance page
  address, Hugging Face code, gateway URL); the instance page's and the Hugging Face's do not select on
  failure (they say "select the ... and copy it"), so they already differ from 5.2.

### Decisions

7. **The loopback note shows only while its section is clean.** While dirty, the note would describe the
   saved value under a field showing another; the confirm's Notices describe the typed one. Hiding is
   simpler and truer than rewording the note for the typed value (which would duplicate the confirm's
   Notices and need a third text for an invalid value). It comes back when the section is clean again:
   Discard is not offered, so that is after a save's re-read, or when the user types the saved value back.
   One rule in `Notes`, so the gateway section follows it too (it has no confirm, but the same
   saved-versus-typed confusion after a refusal: NS4c's leftover). The Notice for the read's `reason`
   stays while dirty: it is about the file, not the value.
8. **A command to type never breaks inside a word.** Each space-separated word of the template before
   the address (`pai`, `node`, `set`, `web-listen`) is its own `span.command-word` (`white-space:
   nowrap`); the spaces between them stay ordinary, so the line breaks only there; the address keeps
   `overflow-wrap: anywhere` (an IPv6 url is longer than a 320 px line). The text, its copy and what a
   screen reader says are unchanged: spans add no characters. Not a non-breaking hyphen (U+2011): a
   pasted U+2011 is not the `-` the shell needs. One small component renders it (the coder names it,
   for example `CommandText`: the template split on its `{0}`, the words before it wrapped, the
   argument after) and both places use it.
9. **The confirm's Notice ends its sentence before the command**, which follows in the same paragraph as
   a `code.mono` rendered by that component, so the command reads as a command there too.
   `settings-web-move-local` loses its `{1}` and the command; its `{1}` value goes to the component.
10. **Copy for the url and the command, the Copy a value shape.** The Moved panel is the one place where a
    user must carry text to another program: the url to a browser that may be on another machine, the
    command to a shell on the server. The link already opens in this tab; Copy is for the other machine.
    Both use Copy a value, and the logic is **extracted now** into one module, `fe/src/CopyValue.tsx`
    (a hook holding the epoch, the emptied status, the selection fallback and the live guard, and the
    icon button), because this slice adds the fourth and fifth copy and 5.2 says "a new copy uses this,
    not a third shape". The gateway URL moves to it in the same slice, its brief 60 tests (CU.5 to CU.7)
    unchanged as the pin. The instance page's and the Hugging Face's copies move later (they change
    behaviour: they would start selecting on failure, as 5.2 already says they do), recorded as a
    leftover, not done here.

### Criteria (slice LO2: the section and the command)

**64 LO.7 The loopback note while dirty.** In every section of Settings > Network, the
`instance-address-local` note shows only while the section is clean (its field equals the value the page
last read). Typing a different value removes it at once; typing the saved value back (or ticking Default
back when the saved line is unset) shows it again; a refusal (422, field error) leaves the section dirty
and the note absent; a save's 204 (and the re-read) makes the section clean and the note follows the new
`effective`. The `reason` Notice is unaffected. The note is removed silently (no live region): the
confirm's Notices and the field carry the news. Tests: `SettingsNetwork36.test.tsx` and
`SettingsNetworkSave55.test.tsx` where they expect the note after an edit or a refusal;
`SettingsWebMove57.test.tsx` gains the dirty-confirm case (the note absent while `-confirm-network`
shows).

**64 LO.8 The command's words.** In the Moved panel, `#moved-command` holds the same text as today
(`pai node set web-listen <back>`, its `textContent` exactly that), each of `pai`, `node`, `set`,
`web-listen` in its own `span.command-word`, separated by plain spaces, then the address as text (or a
span with no class). `.command-word { white-space: nowrap }` is the one new class; `.moved-wrap` stays on
the `code`. At 320 px, 100 % and 200 % text and with 1.4.12 spacing, `web-listen` lies on one line and
nothing scrolls sideways (the review measures each `span.command-word`'s `getClientRects().length` as 1).

**64 LO.9 The confirm's command.** `settings-web-move-local` becomes "This browser is not on the server
machine, and at {0} the web UI answers only there. Only a shell on the server can move it back:" and the
same `p` ends with one space and a `code.mono` rendered as LO.8 (`settings-web-moved-command` filled with
the address the page listened on, today's `{1}`). The Notice's text, read whole, is the same as today, so
the group's `aria-describedby` says the same thing. Test: `SettingsWebMove57.test.tsx` where it matches
the Notice's text (now the sentence plus the code's text).

**64 LO.10 The stub's 204, coherent.** `fe/ux/stub.py` gains `settings=webpinned`: the `web.listen` row
`{"value": "127.0.0.1:23601", "effective": "127.0.0.1:23601", "reason": null}` with its default
`127.0.0.1:23601`, so ticking Default removes the line without moving the address, which is when the bff
answers 204. `settingsput=same` stores the sent line as the other modes do, so the re-read is coherent.
The state `settings-network-web-unchanged` uses `settings=webpinned&settingsput=same` (today's example
ticks Default on `0.0.0.0:23601`, a move the real bff answers with 200, and the status then names an
address the re-read contradicts).

Reflow: `Reflow.test.ts` R1.8 allows the new class `.command-word` (no other class, no id). Code:
`Settings.tsx` (`Notes`), `SettingsNetwork.tsx`, `App.tsx`, the new component, `index.css`, `en_US.json`,
`fe/ux/stub.py`, `fe/ux/check.js`.

UX check, LO2: `settings-network-web-confirm` gains an expect that `fieldset:has(#settings-web-save)`
does not contain `instance-address-local`'s text while the confirm shows (it uses `settings=weblocal`,
whose saved value is loopback, so the note is there before the edit); `settings-network-web-moved` gains
`#moved-command .command-word` count 4 (the 320 px run is the point); `settings-network-web-unchanged`
as LO.10.

### Criteria (slice LO3: Copy)

**64 LO.11 One Copy a value.** The behaviour of 5.2's Copy a value lives in one module,
`fe/src/CopyValue.tsx`, used by Settings > Gateway's client URL (replacing `copyUrl` and its refs) and by
the Moved panel. Brief 60's tests (`SettingsGatewayClientUrl60.test.tsx`, CU.5 to CU.7) pass unchanged.
`GatewayKeys.tsx` (Shown once, a text button), `PageCopy.tsx` (Copy this page), `InstancePage.tsx` and
`HfAccount.tsx` are not touched.

**64 LO.12 Copy the new address.** In the Moved panel, when the link shows, `#moved-link` and a Copy a
value button `#moved-link-copy` (name `settings-web-moved-link-copy`) share one `.field-control` row, the
button right after the link, then `p[role="status"]#moved-link-status`, always in the panel while the link
is. A press copies the link's href exactly as shown; success says `page-copied`; no clipboard or a refusal
selects the link's text and says `settings-web-moved-link-selected`, the focus staying on the button.

**64 LO.13 Copy the command.** When the command shows, `#moved-command` and `#moved-command-copy` (name
`settings-web-moved-command-copy`) share one `.field-control` row, then
`p[role="status"]#moved-command-status`. A press copies `settings-web-moved-command` filled with the old
address, exactly the text shown (the string, not the DOM); success `page-copied`; the fallback selects the
`code`'s text and says `settings-web-moved-command-selected`. The intro line `settings-web-moved-back`
stays above the row.

**64 LO.14 Order and focus in the panel.** The panel still opens with its `h1` focused; Tab then reaches
`#moved-link`, `#moved-link-copy`, `#moved-command-copy`, and nothing else in `main` (brief 57 WA.11's "the
link, then nothing else" amended). No request is sent by a copy (the panel's "no request after the move"
rule holds: the clipboard is local). A copy pressed after the hash changed still works (the panel stays
on hash changes).

Strings (new, LO3):

| Key | English |
| --- | --- |
| `settings-web-moved-link-copy` | Copy the new address |
| `settings-web-moved-link-selected` | Not copied: the address is selected, copy it from there. |
| `settings-web-moved-command-copy` | Copy the command |
| `settings-web-moved-command-selected` | Not copied: the command is selected, copy it from there. |

Changed (LO2): `settings-web-move-local` as LO.9. Reused: `page-copied`, `settings-web-moved-command`.

Accessibility (LO2, LO3):
- The buttons are named by their visually hidden words, which say what they copy, so two Copy buttons on
  one panel are told apart ([2.4.6 Headings and Labels](https://www.w3.org/TR/WCAG22/#headings-and-labels),
  [4.1.2 Name, Role, Value](https://www.w3.org/TR/WCAG22/#name-role-value)); each is 40 px square, above
  the 24 px minimum ([2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- Each outcome is said by its own status line, present before the press
  ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)); the focus stays on the button
  ([3.2.1 On Focus](https://www.w3.org/TR/WCAG22/#on-focus) and 3.2.2 are not triggered: nothing moves).
- Tab order follows the reading order: link, its Copy, the command's Copy
  ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)).
- The command and the url wrap within 320 px with no sideways scroll, at 200 % text and with 1.4.12
  spacing ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow),
  [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text),
  [1.4.12 Text Spacing](https://www.w3.org/TR/WCAG22/#text-spacing)).
- The Clipboard API's `writeText` is available only in a secure context, which a LAN address over plain
  HTTP is not (MDN, https://developer.mozilla.org/en-US/docs/Web/API/Clipboard_API), so the selection
  fallback is the common path on a moved, network-facing web UI, not an edge case.

Layout (LO3): the rows are 5.2's Copy a value. In the panel's `.field-control` the link or `code` is the
flex item that shrinks; its min-content stays the longest command word or, for the address, one
character (`anywhere`), so the button keeps its line at 320 px. The review measures: each button's
centre against its value's first line (within 1 px), the button never on a line of its own at 1280 px,
no sideways scroll at 320 px in base, 200 % and 1.4.12.

Tests that change (LO3): `SettingsWebMove57.test.tsx` (the panel's Tab order and its controls),
`SettingsGatewayClientUrl60.test.tsx` unchanged (it must stay green), `Reflow.test.ts` only if the module
adds a class (it should not: `.ot-add`, `.field-control`, `.visually-hidden` exist).

UX check, LO3: `settings-network-web-moved` gains `#moved-link-copy` and `#moved-command-copy` present and
named, and `#moved-link-status`, `#moved-command-status` in the DOM. Copy itself is not run by the check
(the browsers' clipboard permissions differ); jsdom pins it.

## Clicks

The node page's row: from the Overview, Nodes > host (1, 2 at 320 px), then read. Copy from the Moved
panel: one press per value, instead of a triple-click and Ctrl+C on a long IPv6 url.

## Out of scope

The instance page's and the Hugging Face's copies moving to `CopyValue.tsx` (a later tidy-up: they then
select on failure as 5.2 says, with their failure texts reworded); a link from the node page's row to
Settings > Gateway; the enabled flag on the node page; any other command shown in a sentence (the
`journalctl -u private-ai-gateway` hints on Settings > Gateway: one token, no hyphen break seen; a later
review may extend LO.8's rule to them); the gateway section's network note (`settings-gateway-network`) on
the Network page.

## Open for the user

1. The row on an installed gateway says the state only ("Running", "Stopped"), not whether it starts
   with the system (`pai node show` prints both). Recommended: state only, the Switch's page says the
   rest.
2. Hide the loopback note while the section is dirty (recommended), or reword it for the typed value.
