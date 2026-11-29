# Brief 24: audit of the built pages against the principles (2026-11-23)

The user (2026-11-23), after four requests a designer should have caught ("the designer should know
these things, what UX consultancy is this?", and "pochi click per raggiungere un'azione", few clicks
to reach an action). I read the code of every built page: Overview (`Overview.tsx`, `Instances.tsx`),
Server profiles list and page (`ServerProfiles.tsx`, `ServerProfilePage.tsx`), Instance page
(`InstancePage.tsx`), Models list (`ModelProfiles.tsx`), model profile page (`ModelProfilePage.tsx`,
`ModelProfileCards.tsx`), Node info (`NodePage.tsx`) and About (`About.tsx`). I checked them against
`fe/DESIGN.md` principles 6 to 14 and common admin-console practice. I did not build them: `fe/` is
in use by 17f. Requests already briefed are listed, not repeated: the + spacing (21 TP1c), list adds
as + (16 17b2), Delete as − beside the status and the Save bar at the top (22 22D2).

**Revised 2026-11-25** (designer), after 22D4 and 17f2 were built. 22D4 removed the 22D2 status row:
the model profile page now shows its state as a plain paragraph under the summary line, and its
Delete is the Save bar's first button, with an always-shown reason line in the bar while it cannot
act (22 D4.9, D4.10, D4.14). 17f2 replaced Rename with the display name pencil after the heading.
The table in section 1, A2, A4, A7 and A9 are updated; each change says what changed and why. A3, A5,
A6, A8 and A10 were checked and still hold. The criteria keep their **23 A.n.m** ids so that tests
already written against them stay valid.

## 1. Clicks from the Overview today

Desktop nav, with the profile reached through the list. At 320 px the menu button adds one click to
every task that starts in the nav.

| Task | Path today | Clicks | Target |
|---|---|---|---|
| Start, stop or restart an instance | tile link, then Start | 2 | **1**: the run action on the tile (A1) |
| Switch a model profile on or off | nav Model profiles, then the row's switch | 2 | 2 (fine) |
| Switch the profile you are looking at on or off | back to the list, find the row, switch | 3 or more, plus a filter | **1**: the switch in the page's state line (A2, revised) |
| Delete a switched-on model profile | from the list (22D4): the row's switch, the row's −, confirm | 3 | 3 from the list, unchanged; **3** from the profile page too: switch off, the Save bar's Delete, confirm (A2, revised) |
| Edit one model profile setting | nav, profile, jump toggle (below 1280 px), jump, field, Save | 4 to 5 | 3 to 4 with a setting search (A6) |
| Create a server profile | nav, + (17b2), fill, Create | 3 | 3 (fine) |
| Create a model profile | nav, + (22C), fill, Create | 3 (22C) | 3 (fine) |
| Set an instance's display name | tile, the pencil after the heading, Save (17f2) | 3 | 3 (fine; revised: 17f2 replaced Rename) |
| See which instance serves a model profile | nav, profile page: not shown there either; instance page | 3 or more, by elimination | **1**: a column on the Models list (A3) |
| See a GPU's memory | nowhere on a page (the data is in `GET /api/node/devices`) | not possible | **1**: Node info (A5) |

## 2. Findings, ranked by what a user hits first

Each finding gives its criteria (**23 A.n.m**) for the tester. Texts are proposed keys for
`fe/src/strings/en_US.json`. The user decides the order of the slices; I would take A1 to A3 first.

### A1. Run an instance from its tile (principle 7; the most common task, 2 clicks today)

- **23 A1.1** Each Overview tile ends with the instance page's run buttons for its state:
  - Start, when the state is `inactive` or `failed`;
  - Stop and Restart, when it is `active`.
  They are the same keys and icons as the instance page (`play`, `square`, `rotate-cw`), secondary,
  40 px high, wrapping inside the tile.
- **23 A1.2** One write at a time per tile. While a write runs, the tile's buttons are
  `aria-disabled`. The answer goes in a `role="status"` line, or a `role="alert"` line on failure,
  under the buttons, with the instance page's texts (Action feedback, `fe/DESIGN.md` 5.2); the focus
  stays on the pressed button. The state poll redraws the badge.
- **23 A1.3** The accessible names carry the instance ("Start default", "Stop default"): a visually
  hidden ` default` after the visible verb, so the Tab order through several tiles is unambiguous
  ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels),
  [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name): the visible word starts the name).
- **23 A1.4** The 17c start refusal (`instance-no-model-profiles`) shows in the tile's alert with a
  link to the instance page.

### A2. The model profile page carries its own switch (principles 6, 7, 10)

Today the page only says "switch it on in the list of all model profiles" (`model-profile-off`), so
a page reached from a search or a link sends the user back to a list.

*Revised 2026-11-25*: the first version put the switch in the 22D2 status row, before the −. 22D4
removed that row and the − (the page's Delete is in the Save bar, with its reason line under the
bar's buttons), so A2.1 to A2.3 are rewritten for the current page and A2.4 is new.

- **23 A2.1** The state paragraph under the summary line (22 D4.9, `ModelProfilePage.tsx` about 1787)
  becomes a state line: the same on/off switch as the Models list's row (the same component, named by
  the profile, and the same `PUT /api/profiles/model/{id}/enabled`, with its restart note), then its
  short text, then the line's own `role="status"` and `role="alert"` places for the switch's
  feedback. The texts become `model-profile-on-short` (`Switched on: its engine serves it.`) and
  `model-profile-off-short` (`Switched off: kept, but not served.`). The "To delete it, switch it off
  first." and "switch it on in the list" sentences go: the switch is right there, and the Save bar's
  reason line says the rest. The line stays outside the settings section, above the Save bar (status
  beside its control, principle 10; the bar keeps the edit commands, principle 6).
- **23 A2.2** The switch drives the Save bar's Delete without moving the focus. Switching off makes
  Delete active and removes its reason line (22 D4.14). Switching on makes Delete `aria-disabled`
  again and shows the reason line, `model-profiles-delete-needs-off` ("Switch it off to delete it."),
  which now points at a switch on the same page. The confirm can only be open while the profile is
  off, so a switch-on with the confirm open closes it first. The focus stays on the switch.
- **23 A2.3** The dirty rule. Moving a profile between `models.ini` and `models.ini.disabled` changes
  the document's revision, so a switch under unsaved edits would make the next Save conflict. While
  the page is dirty, the switch is `aria-disabled` and described by `model-profile-switch-dirty`
  (`Save or discard your changes first.`), shown as a line in the state line. After a switch, the
  page reads the document again, so the next Save uses the new revision. This differs on purpose
  from Delete, which does not follow the dirty state (22 D4.10): its question already says the
  unsaved changes go with it.
- **23 A2.4** One write at a time on the page. While the switch's write runs, Delete and Save are
  `aria-disabled`. While a Save or a Delete runs, the switch is. A refusal of the switch goes in the
  line's alert, with the texts the list's row already maps for the same route.

### A3. The Models list shows what serves each profile (principle 11)

The list's rows already carry `assignments` (`GET /api/profiles/model`), but no column shows them;
the Server profiles list already has "Used by".

- **23 A3.1** A column `model-profiles-column-served-by` (`Served by`) after Status lists the
  instances whose `effective` is true, each a link to its instance page (in the instance's 17f name),
  joined by `, `. `model-profiles-served-by-none` (`No instance`) is shown in `--muted`.
- **23 A3.2** The filter also matches these instance names.
- **23 A3.3** At 320 px the column wraps inside the table's scroll box, as the other columns do; the
  table keeps its caption and sort.

### A4. The instance names its address (principle 13)

*Revised 2026-11-25*: the header now starts with 17f2's title row, the id line and the display name
form's place, so the row's place is named.

- **23 A4.1** The instance page's header gains an "Address" row, right after the port line (after
  the 17f2 form's place, never between the id line and the form): `http://<host>:<port>/`, where host
  and port are the server profile's `Host` and `Port`, and a loopback or `0.0.0.0` host is replaced by
  the host name the page was loaded from. Beside it is a 40 px `copy` icon button named `Copy
  address`; its `role="status"` line says `Copied.`, or `Not copied: select the address and copy it.`
  when the clipboard is refused.
- **23 A4.2** When the server profile binds only to loopback and the browser is on another host, the
  row says so (`instance-address-local`: `Reachable only from the server machine itself.`) instead of
  offering a link.
- **23 A4.3** The same address, without the copy button, shows on the Overview tile under the port.

### A5. Node info shows the GPUs' memory (principles 10, 12)

`GET /api/node/devices` gives each GPU's total and free memory at the probe, with `probedAt`. The user
ruled out a refresh (2026-11-20), so this shows the probe and dates it.

- **23 A5.1** Each GPU section of Node info gains `node-gpu-memory` (`Memory`): `{free} MiB free of
  {total} MiB` and a meter (`role="meter"`, `aria-valuenow` the used MiB, `aria-valuemax` the total,
  its name the GPU), with `node-gpus-probed` (`As of {0}`, the local time of `probedAt`) under the
  GPUs' heading.
- **23 A5.2** The meter's fill keeps 3:1 against its track in both themes
  ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)), and the numbers are text, so colour is
  never the only carrier ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).

### A6. Find a setting on the model profile page (principle 7; the page has 12 cards)

- **23 A6.1** At the top of the jump list (and open by default at every width, so below 1280 px the
  jump list toggle is no longer a click on the way), a search field `model-profile-find`
  (`Find a setting`), `type="search"`. Typing filters the jump list to the cards that hold a field
  whose label or key contains the text. Enter goes to the first matching field, opening its card when
  collapsed, and focuses it.
- **23 A6.2** A `role="status"` line says `{0} settings match.` or `No setting matches.`.

### A7. The instance page has a back link like the profile pages (consistency)

*Revised 2026-11-25*: the `h1` now sits in 17f2's title row with the pencil.

- **23 A7.1** `InstancePage.tsx` gains the `chevron-left` back link to the Overview
  (`instance-back`: `Overview`) above the title row (the `h1` and its pencil), as the model and
  server profile pages have it above their heading. The Tab order becomes: the back link, then the
  pencil (17f2.8). At 320 px
  the nav sits behind the menu, so today the only way back is the menu or the browser's Back.

### A8. Save from the keyboard (admin-console practice)

- **23 A8.1** On a page with the Save bar, Ctrl+S (Cmd+S on macOS) presses Save changes when the form
  is dirty and does nothing otherwise, and never opens the browser's save dialog. The bar's Save
  button names it in its description (`save-shortcut`: `Shortcut: Ctrl+S`), and
  `aria-keyshortcuts="Control+S Meta+S"` is set
  ([WAI-ARIA 1.2](https://www.w3.org/TR/wai-aria-1.2/#aria-keyshortcuts)).

### A9. Empty states offer their action (principle 12)

*Revised 2026-11-25*: the Overview has no + yet (17c's create form is not built), so the instances
part waits for it.

- **23 A9.1** `server-profiles-empty` and `model-profiles-empty` are each followed by their list's +
  (17b2, 22C), already open-able from there. Each text gains its next step: `No server profiles yet:
  add one with the + below.` and the like. `instances-empty` gains the same once 17c puts a + on the
  Overview. Until then its text names no action it cannot offer. A failed read (`server-profiles-failed`,
  `model-profiles-load-failed`, the instances failure) gains a `Read again` button
  (`read-again`) that repeats the read and puts the focus on the page heading after it.

### A10. Freshness of what a page shows (admin-console practice)

- **23 A10.1** Node info dates its facts with `node-read-at` (`Read at {0}`, local time) and offers
  `read-again`. About needs nothing: its facts change only at an install.

## 3. Out of scope

Live GPU utilisation, log viewing (the journal), and per-row actions on the Server profiles list
beyond the + all wait for a request: none is a common task today.

## A1 review (designer, 2026-11-25)

Driven in Chromium, Firefox and WebKit at 1280 and 320 px, light, dark, 200 % text and (Chromium)
forced colours, on the stub's four tiles (`list=many`: running, stopped, failed, starting;
`build/ux-review/a1.js`).

Met:
- A1.1: the buttons are 40 px high (63 px at 200 %) and wrap inside the tile; no sideways scroll.
- A1.2: the focus stays on the pressed button through 204, 409 and 504.
- A1.3: the names carry the tile's name ("Start Coding assistant", "Start llama.cpp :8580"): the
  17f display name the tile shows, which reads better than the id the brief's example gave.
- A1.4: the link to the instance page is there (`#/instances/coder`).
- Forced colours draws the buttons.
- Accepted deviation: every tile shows all three verbs, with the ones its state cannot take
  `aria-disabled`, as the instance page does (`RunButtons`), not only the state's verbs as A1.1
  listed. That keeps one pattern on both pages.

Not met:
- **D1 (A1.4): the 17c refusal reads "The request did not go through. Try again."** Trying again
  cannot help. `failureText` (`fe/src/run.ts` 93-113) has no case for `instance-no-model-profiles`,
  and the strings file has no text for it, so it falls to `request-failed`. The instance page has
  the same fault. Proposed key: `api-instance-no-model-profiles`, "{0} has no model profile to
  serve: assign one on its page first." (`{0}` the instance's name), followed by the existing link.
- **D2 (A1.2): a Start or Restart that the manager accepted leaves the status line empty.** The
  Overview is not polled (1c.41), so the one fresh read usually returns `activating` (or the old
  state), `settledText` returns null, and the line is set to '' (`fe/src/Instances.tsx` about
  515-519). The user sees no answer, and the badge may stay at Starting until the next visit.
  Proposed: when `settledText` is null after a 204, the line reads `run-requested`, "Sent. The
  state shown is as of now: open the instance page to follow it." with `run-open-page` as a link,
  as for D1.

The UX check waits for the fix (the states change).

### A1 re-check (designer, 2026-11-25)

D1 and D2 met in Chromium, Firefox and WebKit (`build/ux-review/a1b.js`).
- A 204 reads "Sent. The state shown is as of now: open the instance page to follow it." with the
  link.
- The 409 reads "llama.cpp :8580 has no model profile to serve: assign one on its page first." with
  the link.
- A 504 reads the not-confirmed text.
- The focus stays on the pressed button.

UX check: Chromium and WebKit pass all 198 states each; Firefox has only its known 22D4 segfault.
A1 accepted.

### A2 review

Built in `fe/src/ModelProfilePage.tsx` (state line 1880-1910, `doSwitch` 1012-1052) and
`fe/src/modelProfileSwitch.ts`, measured in Chromium, Firefox and WebKit at 1280 and 320 px, 320 px
at 200 % text, dark, and Chromium forced colours (`build/ux-review/a2.js`, the PUT answered after
1.5 s through `page.route`).

- A2.1 met. The line sits under the summary and above the settings section in every view. The
  switch is named by the profile (`aria-labelledby="page-heading"`), 44 x 24 px (2.5.8), and the
  short texts are `model-profile-on-short` and `model-profile-off-short`. Its status reads
  "Switched Qwen3-27B off." No sideways scroll at 320 px or 200 % text (1.4.10).
- A2.2 met. Switching off drops Delete's `aria-disabled` and its reason line, and switching on
  brings them back. Switching on with the confirm open closes it (`canDelete && confirming`, 1943).
  The focus stays on the switch after every answer (2.4.3).
- A2.3 met. Once a field is edited the switch is `aria-disabled`, described by
  `model-profile-switch-dirty`, whose line shows. A press sends no PUT.
- A2.4 not met (D1). While the switch writes, Delete is held, but Save is not. Edit a field during
  the write and Save turns active (`aria-disabled` absent), and `save()` (1551) has no `switching`
  guard. The SaveBar gets `saving={phase === 'saving'}` (1925) and nothing about the switch.
  Save must stay `aria-disabled`, and `save()` must refuse, while `switching` holds.
- D2 (minor, wording). During the switch-off write Delete stays held, which is right, but its
  reason line reads "Switch it off to delete it." while the switch already shows off: the line
  passes `deleteHint` whenever `deleteDisabled` (1940-1941). Show the reason only while `!canDelete`.
  During the write, Delete stays `aria-disabled` with no description (1.3.1: the description must
  match the state).

Dark and forced colours: the line's text takes the page tokens. The forced-colours switch keeps a
visible border, the same as the list's.

UX check (204 states per browser): Chromium and WebKit pass. The one failure is Firefox's known 22D4 page crash. A2 not accepted until D1 is fixed; D2 is minor.

### A2 re-check (designer, 2026-11-25)

Measured with `build/ux-review/a2.js` in Chromium, Firefox and WebKit, after `npm --prefix fe run build`.

- D1 met. If a field is edited while the switch writes, Save stays `aria-disabled`, and
  `save()` refuses while `switching` holds (`ModelProfilePage.tsx` 1565, `saveDisabled` 1948).
  After the write the edit is kept and Save is active again. Discard stays active, which is right:
  it sends nothing.
- D2 met. During the switch-off write, Delete is `aria-disabled` and has no reason line (1956-1958).
  A switched-on profile still shows `model-profiles-delete-needs-off`.

The DOM of the UX check's states is unchanged (the difference shows only during a write), so the
full check was not rerun. A2 accepted.

## 4. Re-triage after the instance profiles (designer, 2026-11-29)

Read on main with `fe/dist` built (IP6 and CP closed), against the stub at 1280 px
(`build/ux-review/cp3/count.js`). Each item is done, obsolete or still open; a still-open item is
rewritten below with its acceptance items. The **23 A.n.m** ids of the open ones are kept, so a test
names them as before. Sizes: S (one file, about 5 tests), M (two or three files, about 12 tests), L
(a bff or several pages).

| Item | Verdict | Why |
|---|---|---|
| A3 | done, except A3.2 | The Models list's Used by column (IP5, `ModelProfiles.tsx` 600 to 625) lists the instance profiles; "what serves" is now an instance profile, not an instance. The filter still matches only the id and the model file (`matches`, 270). |
| A4 | still open, rewritten | The Address section (26.14) edits host and port, but nothing shows the address as a link, copies it, or puts it on the tile. |
| A5 | still open, unchanged | Node info shows no GPU memory; only the GPU card of a profile page dates the probe. |
| A6 | still open, deferred | The model profile page now has 8 cards and 59 controls (about 4 250 px), the entry page 8 cards: the jump list reaches each card in one step. A search pays only once a page grows again; after 2.99.1. |
| A7 | still open, unchanged | The instance page has no back link (the profile pages do). |
| A8 | still open, unchanged | No page binds Ctrl+S. |
| A9 | still open, rewritten | The empty texts name no action and no failed read offers Read again; the Overview now has its + (17c). |
| A10 | still open, folded into A5 | Node info's read time is the same line as A5's probe time. |
| K1, K2 | still open, unchanged | Only Assets collapses; brief 23 is unbuilt. Its criteria stand; the entry page (26.10) joins K1 as the third page, with the model profile page's ids. |
| 22E | still open, unblocked | The bff's model profile save now takes `model`, `hf-repo` and `hf-file` (`crates/bff/src/model_profiles.rs` 479 to 500, `model-profile-model-not-listed`), so its section 0 prerequisite is met. Brief 22 22E stands as written. |

### A3.2 (S)

- **23 A3.2** The Models list's filter also matches the ids in each row's `usedBy`, letter case
  aside: typing `office` keeps the rows an instance profile `office` lists. The filter's status line
  counts them as today.

### A4, revised (M)

The address is the instance's (26.14), so it reads from the instance record (`hostname`, `port`).

- **23 A4.1** The instance page's header gains, after the Port line, an Address line: a link
  `http://<host>:<port>/` opening in a new tab, where a host of `127.0.0.1`, `::1`, `localhost`,
  `0.0.0.0` or `::` is shown as the host name the page was loaded from (`location.hostname`). Beside it,
  a 40 px icon button `instance-address-copy` ("Copy address", Lucide `copy`); its status line says
  `instance-address-copied` ("Copied.") or `instance-address-copy-failed` ("Not copied: select the
  address and copy it.") when the clipboard refuses
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)).
- **23 A4.2** When the host is a loopback one (`127.0.0.1`, `::1`, `localhost`) and the page was loaded
  from another host, the line shows `instance-address-local` ("Reachable only from the server machine
  itself.") instead of the link and the copy button.
- **23 A4.3** The Overview tile's Port row becomes Address with the same link text (no copy button),
  so a user reaches the chat in one click from the Overview (principle 7).
- **23 A4.4** After an address save (26.14) the line shows the saved address.
- Acceptance: the link's text and `href` for each host case; copy success and refusal; the loopback
  line; the tile's link; no sideways scroll at 320 px with a 39-character IPv6 host
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- Rulings (designer, 2026-11-29, on the tester's open points):
  - An IPv6 host is written in brackets in both the link text and the `href`
    (`http://[fd00::5]:8080/`), as [RFC 3986 3.2.2](https://www.rfc-editor.org/rfc/rfc3986#section-3.2.2)
    requires. `location.hostname` already comes bracketed for an IPv6 page host
    ([URL standard, host serializing](https://url.spec.whatwg.org/#host-serializing)), so the code
    must not add a second pair. The copy button copies the same text.
  - A record whose `hostname` is `null` or empty counts as loopback. With no host, the instance
    falls back to the server profile's `Hostname` (`launch::with_record_address`), and llama-server's
    default is `127.0.0.1` ([its README](https://github.com/ggml-org/llama.cpp/blob/master/tools/server/README.md),
    `--host`). The row does not carry the profile's value, so this is the safe reading: at worst the
    page says "only from the server machine" for an instance that listens wider.
  - The link opens in a new tab with `target="_blank" rel="noopener noreferrer"`, both on the page
    and on the tile. It adds no "new tab" text or icon: that is advisory
    ([G201](https://www.w3.org/WAI/WCAG22/Techniques/general/G201)), not AA, and here the target is
    a chat the user expects in its own tab.
  - The tile's row label is "Address" and reuses `instance-address-title`. The page's Address line
    uses the same key, so no new string is needed.

### A5 with A10 (M)

- **23 A5.1, revised 2026-11-29 (the match ruling).** The two reads share no key: a GPU of
  `GET /api/node` carries `pci` (`pai_core::host::GpuDriver`, `0000:03:00.0`) and no backend id; a row
  of `GET /api/node/devices` carries `id`, `name`, `backend`, `totalMib` and `freeMib`
  (`pai_core::devices::DeviceOption`, parsed from `--list-devices`) and no PCI address. A name match
  fails on this node (two identical R9700s, and each card once per backend with its own free figure),
  so the meters do **not** go into the GPU sections. They form their own section after the GPUs:
  `h2` `node-gpu-memory-title` ("GPU memory"), then `node-gpus-probed` ("As of {0}", local time of
  `probedAt`), then one row per probe row that is not the CPU, in the probe's order: the label
  `node-gpu-memory-device` ("{0}: {1}", the `id` and the `name`, e.g. "ROCm0: AMD Radeon AI PRO
  R9700"), `node-gpu-memory` ("{0} MiB free of {1} MiB") and the meter of the original A5.1, named by
  the label. One card seen by two backends is two rows (Vulkan0 and ROCm0): each is what
  `--device` with that id gets, and their free figures differ for real. Identical cards are told
  apart by their ids, never merged. With `devices` empty the section shows `node-gpu-memory-none`
  ("No GPU was found by the engine's probe."); with the read failed, the section shows the page's
  read failure and Read again (A9.2). Folding a meter into its GPU section waits for the probe to
  carry a PCI address (a bff and manager change, not this slice).
- **23 A10.1** The page's facts line reads `node-read-at` ("Read at {0}", local time) under the `h1`,
  with a secondary button `read-again` ("Read again") that reads both routes again, keeps the page,
  and says `node-read-again-done` ("Read again at {0}.") in a status line.

### A7 (S)

- **23 A7.1** as written above (the back link to the Overview before the title row, Tab order back
  link then pencil).

### A8 (S)

- **23 A8.1** as written above, on every page with the Save bar: the model profile page, the entry
  page (26.11) and the server profile page.

### A9, revised (S)

- **23 A9.1** The empty texts name their next step, each followed by its list's existing `+`:
  `server-profiles-empty` "There are no server profiles yet: add one with the + below.",
  `model-profiles-empty` "There are no model profiles yet: add one with the + below.",
  `instance-profiles-empty` "There are no instance profiles yet: add one with the + below.",
  `instances-empty` "No instances are configured: add one with the + below."
- **23 A9.2** A failed list read (`server-profiles-failed`, `model-profiles-load-failed`,
  `instance-profiles-failed`, the instances failure) is followed by `read-again` ("Read again"), which
  repeats the read; the focus goes to the page's `h1` once the read answers.

## 5. Recommended order (designer, 2026-11-29)

A7, A9 and A3.2 together (S, one run); then A4 (M); then K1 then K2 (brief 23); then A5 with A10
(M); then A8 (S); then 22E (L, brief 22); A6 after 2.99.1.

## 6. LIC2: the About page names the licence and the source (designer, 2026-11-29)

The framework is AGPL-3.0-or-later since slice LIC (user, 2026-11-26; `LICENSE` is the GNU AGPL
version 3 text, every crate's `Cargo.toml` says `AGPL-3.0-or-later`), and the web UI is a network
service, so it offers its users the source ([AGPL v3 section 13](https://www.gnu.org/licenses/agpl-3.0.html#section13)).
The engine llama.cpp stays MIT and is not named here.

- **LIC2.1 Where.** Two rows join the About page's list (`About.tsx`, the `dl.assets`), after the
  operating system row, in this order: License, then Source code. They show only when the versions
  read succeeded, like the rows above them (the texts are constant, but a page that failed to read
  keeps its one sentence).
- **LIC2.2 The texts.**

| Key | English |
|---|---|
| `about-license` | `License` |
| `about-license-name` | `GNU AGPL v3 or later` |
| `about-source` | `Source code` |
| `about-source-link` | `github.com/badbat75/llama-cpp-framework` |

  "License" is spelled as the licence's own title spells it, the strings file being `en_US`.
- **LIC2.3 The links.** `about-license-name` is a link to
  `https://www.gnu.org/licenses/agpl-3.0.html` (the FSF's page of the text `LICENSE` holds);
  `about-source-link` is a link to `https://github.com/badbat75/llama-cpp-framework` (`git remote -v`,
  origin). Each link's accessible name is its visible text
  ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name), [2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context):
  the row's `dt` gives the context). Both open in a new tab with `target="_blank"
  rel="noopener noreferrer"`, as A4's address link does, with no new-tab text (A4 ruling: advisory,
  G201). The URLs are constants in the code, not user text; the link texts are strings.
- **LIC2.4 The version.** The link goes to the repository, not to a tag or commit: the page already
  names the version in its first row, the release tags carry each version's source, and the build
  knows no commit (`GET /api/version` answers the version only), while a link to a tag that does not
  exist yet (an untagged build: the remote's newest tag is `2.4.0`) would be a broken link. See the
  question below.
- **LIC2.5 Acceptance.** The two rows, in that order, after the OS row; each link's text, `href`,
  `target` and `rel`; the rows absent while loading and after a failed read; no sideways scroll at
  320 px (the URL text wraps: [1.4.10](https://www.w3.org/TR/WCAG22/#reflow)); `en_US.json` gains
  exactly the four keys. The UX check's existing `about` state covers the page; no new state.
- **Out of scope:** the engine's licence, a third-party notices page, the CLI's `--version` text.
