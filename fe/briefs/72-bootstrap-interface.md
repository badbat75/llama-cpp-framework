# Brief 72: the Bootstrap interface picked from the node's interfaces (step 13f, slice BL6n)

Criteria are numbered **BI72.n** (test names cite them so: `BI72.4`); `BI.n` is brief 66c's. One slice
of the tester's size, web only: no bff, manager or `pai` change.

The server profile page's **Bootstrap interface** (RCCL's `NCCL_SOCKET_IFNAME`, brief 47, the key
`NcclSocketIfname`) stops being a free text field. It becomes a **radio list of the node's
interfaces**, read from `GET /api/node/interfaces`, drawn with brief 66's rows: loopback first and the
default, exactly one picked, a saved name the list lacks still shown, picked and kept, with a note
(user, 2026-12-11, `PLAN.md` BL6n).

Why a radio list (user's requirement, and the better design): the variable takes one name (brief 47
decision 2 refuses NCCL's lists), so a radio says "exactly one" by its role; picking from what the
machine has removes the typo that brief 47's text field allowed, and the row line shows at a glance
that a card is down or has no address, which is the very failure the field exists to avoid.

## 0. What exists (main at b8ec625c)

- The field: `fe/src/ServerForm.tsx` ~1269 to 1289, a `TextField` after the AllReduce select, shown at
  `default` and `nccl`, hidden at `internal` and `none`, its value kept while hidden, shown again by a
  check or a refusal (`ifnameRevealed`, brief 47 NS.9). Draft ~200 (`shown(v.NcclSocketIfname)`, `null`
  when the read gave no key), body ~331 (`folder()`: blank sends `null`), check `ifnameError` ~373
  (the rule `/^(?!\.{1,2}$)[A-Za-z0-9._-]{1,15}$/`), refusal `nccl-ifname-bad` ~441.
- The read and the rows: `GET /api/node/interfaces` answers `[{name, up, loopback, addresses: [{ip,
  scope}]}]`, failures 401 `session-required`, 503 `client-unavailable`, 502 `client-other` (brief 66
  section 0). `fe/src/BindChoice.tsx` already parses it (`interfacesIn`) and writes each row's line
  (`ifaceLine`: link-local left out, `(public)`, `down`, `no address now`).
- The page's other node read: `fe/src/ServerProfilePage.tsx` ~180 to 215 reads `/api/node/devices` at
  arrival and passes `devices`, `devicesReading` and `onReadDevices` to `ServerForm` (~868); the
  interface read follows the same path.
- `pai` sets the same key with `pai server set --nccl-socket-ifname <name>` (brief 47 NS.13), typed,
  not picked; `pai node interfaces` lists the same rows. Difference on purpose: the page offers only
  what the node has (plus the saved name); `pai` takes any name passing the rule, as scripts need.

## 1. Design

### 1.1 What the user sees (1280 px; at 320 px the label column stacks above, as every Field)

    Bootstrap interface (?)  (•) lo
                                 loopback, the default: always works on one node, even at boot
                             ( ) eno1
                                 192.168.50.210, 2001:db8::7 (public)
                             ( ) wlan0
                                 down; no address now
                             ( ) eth9                                   (only when saved and not listed)
                                 not on this machine now: ...

- **Markup** (reuses brief 66's Bind choice rows, `fe/DESIGN.md` 5.2 "Bind choice" and the new
  "Interface pick"): one `fieldset.field` named by its legend (`server-nccl-ifname`, in one
  `span.field-label`, with the field's hint button as today), then ONE column wrapper (the playbook's
  `.field` pitfall) holding a `ul.check-list role="list"`, one `li` per row; each row a `label.check`
  with a native `input type="radio"` (one `name` per form) and the name in a span (monospace, weight
  600, `overflow-wrap: anywhere`, `min-width: 0`), then the row's `p.muted` line, the radio's
  `aria-describedby`. After the list: the read's state line or button (1.3). The Field's `changed`
  mark and error slot as every Field.
- **Rows, in this order**:
  1. **Loopback**: always first, always labelled `lo` (the name the launch exports when the key is
     unset, brief 47 decision 1), line `server-nccl-ifname-loopback`. Shown in every read state.
  2. **Each listed interface** with `loopback: false` whose name passes brief 47's rule, in the
     manager's order, its line `ifaceLine` exactly as brief 66 2.1 (the coder exports it). Interfaces
     with `loopback: true` get no row of their own (`lo` stands for them, as localhost does in 66). A
     name outside the rule (a Windows friendly name such as `Ethernet 2`, or the stub's 31-character
     one) gets no row: a save would refuse it (decision 2). A down interface or one with no address is
     offered, its line saying so (66 Q5).
  3. **The saved name, when it is not `lo` and no row 2 carries it** (an unplugged card, a name
     written by hand, a value outside the rule): after the listed rows, picked, line
     `server-nccl-ifname-missing` once the read answered (no line while pending or failed, 1.3).
- **Which radio is checked**: the draft's name. A draft of `""` (the key unset) or `lo` checks the
  loopback row. Exactly one radio is checked at any time.
- **Hidden and shown** exactly as today (brief 47 NS.1, NS.2, NS.6, NS.9): only the control changes.

### 1.2 What the save sends (the interface name, as today)

- A listed or saved row sends its name: `"eno1"`, `"eth9"`.
- The loopback row sends what the file held when that was loopback: `null` when the read gave `""`
  (unset, the file keeps its commented hint line), `"lo"` when the file said `lo`. So picking another
  row and coming back to loopback is clean again (brief 66 2.2's rule), and a file is never rewritten
  from unset to `lo` by a click.
- Checking a radio writes nothing ([3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input)); the
  page's Save sends the whole document as today.

### 1.3 The interface read's states (brief 66 2.3, reused)

- **Read once at page arrival**, by `ServerProfilePage` beside `/api/node/devices`, passed to
  `ServerForm` as the devices read is; read again only by Read again. Not on a save, not when the
  AllReduce select shows the field, not polled.
- **Pending**: the loopback row; then the saved name's row when it is not `lo` (picked, no line);
  then `p.muted` `bind-reading`.
- **Answered with no row 2** (only loopback, or only names outside the rule): the loopback row, the
  saved name's row if any, then `p.muted` `bind-none-found`.
- **Failed** (any non-2xx but 401, or no answer): as pending, with `p.muted` `bind-read-failed` and a
  `.secondary` button `bind-read-again` in place of `bind-reading`. Save still works. A 401 is handled
  as the page's devices read handles it.
- **Read again**: the line becomes `bind-reading`, the button stays focused until the answer, then the
  focus goes to the checked radio. The rows stay mounted across the re-read, so a radio the user
  picked keeps its row and its check (66 `pendingRows`).

### 1.4 Errors

- The client check stays (brief 47's rule), reached now only by a hand-written value: Save with such a
  name in the draft (even untouched, since the page sends the whole document, as today) shows
  `field-error-nccl-ifname` (reworded) under the field, the checked radio `aria-invalid="true"` and
  described by the error, focus on it, no request.
- A 422 `nccl-ifname-bad` `[value]` shows `api-nccl-ifname-bad` (reworded) the same way.
- NS.9 holds: an error on the field while the select hides it shows the field until the select
  changes or a save succeeds.

## 2. Texts (`fe/src/strings/en_US.json`)

New:

| Key | English |
| --- | --- |
| `server-nccl-ifname-loopback` | `loopback, the default: always works on one node, even at boot` |
| `server-nccl-ifname-missing` | `not on this machine now: the library cannot connect on it, and the engine falls back to the internal AllReduce` |

Reworded (key kept):

| Key | English |
| --- | --- |
| `server-nccl-ifname-hint` | `The network interface the collective library (RCCL, or NCCL on CUDA) uses to connect the GPUs when the instance starts.\nOn one node every GPU runs in one process, so lo, the loopback interface, always works, even at boot before the network card has an address. A network card with no address yet makes the library fail, and the engine falls back to the internal AllReduce without a warning.\nKeep lo unless you have a reason to choose another interface.\nVariable: NCCL_SOCKET_IFNAME` |
| `field-error-nccl-ifname` | `This is not one interface name, so it cannot be saved. Choose an interface from the list.` |
| `api-nccl-ifname-bad` | `{0} is not one interface name. Choose an interface from the list.` |

Kept: `server-nccl-ifname` (`Bootstrap interface`), `server-allreduce-hint` (its "Shows the Bootstrap
interface field below." stays true). Reused from brief 66 unchanged: `bind-reading`,
`bind-none-found`, `bind-read-failed`, `bind-read-again`, `bind-iface-down`, `bind-iface-no-address`,
`bind-address-public`. Retired: `server-nccl-ifname-default` (no placeholder; grep first, its only
users are `ServerForm.tsx` ~1286, `fe/src/test/bff.ts` 483 and `ServerNcclSocketIfname47.test.tsx`).
`lo` is a name, not a string.

## 3. Acceptance (BI72.n)

Fixture: `INTERFACES` of `fe/src/test/bff.ts` (lo loopback; eno1 up, 192.168.50.210 private, fe80::7
link-local, 2001:db8::7 public; wlan0 down, none), the document at `CudaAllreduce: null` unless said.

- **BI72.1** The field is a group named `Bootstrap interface` (`getByRole('group', {name})`) holding
  radios, no textbox; its hint button as before. Shown and hidden as NS.1 and NS.2 (hidden at
  `internal` and `none`, out of the Tab order); a document without the key shows no field (today's
  `null` draft).
- **BI72.2** Rows in order `lo`, `eno1`, `wlan0`; each radio's accessible name is the name alone, its
  description the line: `lo` `server-nccl-ifname-loopback`; `eno1` `192.168.50.210, 2001:db8::7
  (public)` (no fe80); `wlan0` `down; no address now`. No row for a `loopback: true` interface other
  than `lo`'s, nor for a listed name outside the rule (add `{name: 'Ethernet 2', up: true, loopback:
  false, addresses: []}` to the reply: no row).
- **BI72.3** Checked radio: `NcclSocketIfname: null` (unset; `""` in the draft) checks `lo`;
  `"lo"` checks `lo`; `"eno1"` checks `eno1`. Exactly one radio checked in each.
- **BI72.4** A saved `"eth9"` shows an `eth9` row after `wlan0`, checked, described by
  `server-nccl-ifname-missing`; Save after another field's edit sends `NcclSocketIfname: "eth9"`.
- **BI72.5** Save bodies: from unset, check `eno1`, Save sends `"eno1"`; from `"eno1"`, check `lo`,
  sends `null`; from `"lo"`, check `eno1` then `lo`, the field is clean (no changed mark, the SDK
  card's count unchanged) and a Save after another edit sends `"lo"`; from unset, `eno1` then `lo` is
  clean and sends `null`. Checking a radio sends no request.
- **BI72.6** Pending (interfaces reply held): the `lo` row and, for a saved `"eno1"`, an `eno1` row
  checked with no description, then `bind-reading`; Save works and sends `"eno1"`. When the reply
  comes, the rows of BI72.2 show and `eno1` stays checked.
- **BI72.7** A reply of the `lo` interface alone: the `lo` row then `bind-none-found`.
- **BI72.8** Failed (503 `client-unavailable`): `bind-read-failed` and the button `bind-read-again`;
  a saved `"eno1"` keeps its checked row; Save works. Read again shows `bind-reading` with the focus on
  the button, then, on success, the rows of BI72.2 and the focus on the checked radio. The page sends
  exactly one `GET /api/node/interfaces` at arrival, none on Save or on moving the AllReduce select.
- **BI72.9** Errors: a saved `"^lo"` shows a checked `^lo` row; an edit elsewhere then Save shows
  `field-error-nccl-ifname` under the field, the checked radio `aria-invalid="true"` with the error's
  id in its `aria-describedby` and focused, no PUT. A 422 `{key: "nccl-ifname-bad", args: ["^lo"],
  field: "NcclSocketIfname"}` shows `api-nccl-ifname-bad` filled with `^lo` the same way. NS.9's
  reveal holds with the radio as the focused control.
- **BI72.10** Keyboard: Tab from the AllReduce select reaches the field's hint button, then the checked
  radio (one stop for the group), then Read again when shown, then the CUDA graphs checkbox; arrow
  keys move the check between radios and send nothing
  ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard), [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order),
  [3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
- **BI72.11** Strings: the two new keys and three rewordings carry section 2's exact English;
  `server-nccl-ifname-default` is gone from `en_US.json` and from the code.
- **BI72.12** UX check (section 5): the new states pass axe-core and show no sideways scroll at 1280
  and 320 px, light and dark, in the three engines.

## 4. Accessibility (WCAG 2.2 AA)

- **Structure**: a `fieldset` named by its legend, native radios each in its own `label`, the list a
  `ul role="list"`, the row line the radio's description, so `(public)`, `down` and the missing note
  are heard with the name and are words, not colour
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value),
  [1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)). The visible name is the whole accessible name
  ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); the hint as every Field hint
  ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
- **What a screen reader says** (words vary by reader; not measured): on Tab into the group, "Bootstrap
  interface, group, lo, radio button, checked, 1 of 3, loopback, the default: always works on one
  node, even at boot"; on Down, "eno1, radio button, checked, 2 of 3, 192.168.50.210, 2001:db8::7
  (public)". The read's lines are static text, not live; Read again's result is told by the focus
  landing on the checked radio. Errors as 1.4: under the field, the radio marked and described, the
  text naming the next step ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- **Size and reflow**: each label at least 24 px high
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); at 320 px the legend stacks above the
  list, each line wraps under its name, and the page has no sideways scroll with a 15-character name,
  a long public IPv6 line, the missing note and the error, at 200 % text and with 1.4.12 spacing
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text),
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)); the focused radio not under the sticky Save
  bar ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).

## 5. Tests and the UX check (for the tester and the coder)

- Vitest: `fe/src/ServerNcclSocketIfname47.test.tsx` changes where it reads the textbox (NS.3's input
  and placeholder, NS.5's typed values, NS.7's typed names, NS.8, NS.9, NS.10, NS.12, and the strings
  test at ~508): name each in the red run; NS.7's accepted and refused lists stay pinned on the rule
  through saved values (BI72.9). The harness already answers `/api/node/interfaces` with `INTERFACES`
  (`fe/src/test/bff.ts` ~4041); tests that count a server profile page's requests gain that one GET.
- Stub (`fe/ux/stub.py`): a new knob `ifname=<value>` sets the default server document's
  `NcclSocketIfname` (absent: today's `None`); `ifaces=ok|down|empty` and `allreduce=nccl` exist.
  The stub's 31-character interface (with the long public IPv6 address) is outside the rule, so this
  field offers it no row; the long-name case is the missing row with a 15-character name instead.
- `fe/ux/check.js` states (hash `#/profiles/server/default`, the SDK card opened if folded, as the
  existing SDK states do):
  - `server-profile-nccl` (kept, `session=admin&key=shown&allreduce=nccl`): expect
    `fieldset:has(> legend :text-is("Bootstrap interface"))` (the playbook's selector pitfall) holding
    a checked radio named `lo`.
  - `server-profile-nccl-missing` (new): `...&allreduce=nccl&ifname=enp19s0f1np1x` (15 characters):
    expect the checked row with `server-nccl-ifname-missing`.
  - `server-profile-nccl-down` (new): `...&allreduce=nccl&ifaces=down&ifname=eno1`: expect
    `bind-read-failed` and the `bind-read-again` button.
  - `server-profile-nccl-error` (reworked): `...&allreduce=nccl&ifname=^lo`; `opens`: click the CUDA
    graphs checkbox (its control id ends `-CudaDisableGraphs-control`; the coder confirms), then
    `main .save-bar`, then Save, then `[id$="-NcclSocketIfname-error"]`; measures the error and the
    Save bar at 320 px and 200 %.
  The empty read is covered by Vitest (BI72.7), not a UX state.

## 6. Out of scope

- A confirm before saving a public interface (brief 66 asks before a service listens there; here the
  line marks it, decision 5).
- Several loopback interfaces, or a loopback named other than `lo`: only `lo` is offered for loopback.
- Changing `pai` (it stays typed, section 0), the launch, the rule, the bff, or brief 47's hide rules.
- Polling the interface list; RCCL on Windows (brief 47 section 5).

## 7. Decisions taken (to confirm; the user was away)

1. **The loopback row keeps the file's form**: it sends `null` when the key was unset (the file keeps
   its commented line, the launch exports `lo`) and `"lo"` when the file said `lo`; never rewrites
   one into the other. Alternative: always send `"lo"`.
2. **Names outside brief 47's rule get no row** (Windows friendly names with spaces, names over 15
   characters): a save would refuse them. Alternative: show them disabled with a reason.
3. **The missing note names the consequence** (a new key) rather than reusing `bind-iface-missing`
   ("not on this machine now"): here a missing card silently drops the instance to the internal
   AllReduce, which the user should read.
4. **A down or address-less interface is offered** (brief 66 Q5), its line saying `down` or
   `no address now`.
5. **No confirm for a public interface**: the row says `(public)`; the bootstrap is a short-lived
   socket of one process on one node. Alternative: brief 66's public confirm group.
6. **The read happens at page arrival** even when the field is hidden, beside the devices read, so
   showing the field by the select never waits.
7. **The loopback row is always labelled `lo`** (what the launch exports), whatever the read calls
   its loopback interface.
