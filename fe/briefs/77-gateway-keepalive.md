# Brief 77: Settings > Gateway, the TCP keepalive fields (GQ7c)

Four new fields at the end of the Address and limits section of `#/settings/gateway`
(`fe/src/GatewayBindSection.tsx`, inside `SettingsGateway.tsx`): whether the gateway probes idle
connections (keepalive on or off), the idle time before the first probe, the time between probes and
how many unanswered probes close the connection. One set for the connections from clients and to the
instances alike. Saved by the section's one Save with the address and the five limits (brief 68 GQ5,
brief 75), the gateway restarting as today. Criteria `77 KA.n`; `grep -rn "KA\." fe/src` finds
nothing (2026-12-12).

Grounded in (read 2026-12-12, HEAD 286dd3c9):
- `ARCHITECTURE.md` "TCP keepalive on the gateway's sockets (GQ7 ...)" (line ~7621): the four members
  after `affinityTtl`; `keepalive` on/off (default on; off sets nothing on the sockets, the three
  figures kept and still judged at every save and at start); `keepaliveIdle` 10 to 7200 s (30),
  `keepaliveInterval` 1 to 300 s (10), `keepaliveCount` 1 to 127 (3); a silent peer dropped about
  60 s after its last byte with the defaults (30 + 3 x 10); a count of 1 allowed but advised against
  (RFC 1122 4.2.3.6); probes do not refresh a proxy that ends TCP; part (4) leaves "disabled or not"
  to the designer.
- `crates/core/src/client.rs` 1778 `gateway_row_json`, `crates/core/src/node_settings.rs` 96 to 109:
  each figure is `{value: string | null, effective: number}` (**`value` is the file's line as text**,
  `"16"`), the switch `{value: boolean | null, effective: boolean}` (`value` null when the file has no
  line or a line that is no boolean). `crates/bff/tests/gq3_gateway_setting.rs` 550 pins
  `{"value": "16", "effective": 16}` on the bff's read.
- `crates/bff/README.md` lines 166 and 168: `PUT /api/settings/gateway` takes the four members
  (`keepalive` a JSON boolean, `null` removing a line), 422 `{key, args, field}` with `field`
  `keepalive`, `keepaliveIdle`, `keepaliveInterval`, `keepaliveCount`; `crates/bff/src/node.rs` 813
  to 816 map `gateway-keepalive-invalid`, `-idle-invalid`, `-interval-invalid`, `-count-invalid`.
- `pai` (GQ7b, `crates/core/strings/cli.toml` 884 to 895): `pai node show` prints `Keepalive: on`,
  `Keepalive idle: 30 s`, `Keepalive interval: 10 s`, `Keepalive count: 3`; `pai node set gateway
  --keepalive on|off|default`, `--keepalive-idle`, `--keepalive-interval`, `--keepalive-count`
  (`default` sends `null`). The page's labels follow these names (principle 1).
- `fe/src/GatewayBindSection.tsx` (the five limits: `figuresOf` 270, `FIGURE_IDS` 308,
  `FIGURE_BOUNDS` 320, `FIGURE_NAMES` 330, `FIGURE_LABEL` 341, `FIGURE_UNIT` 352, `FIGURE_REFUSAL`
  371, `figState`, `figIsDirty`, `sentFigures` 1221, the page check 1354, `figureClash` 1461, the
  JSX 1580 to 1700), `fe/src/Field.tsx` (`DefaultBoxField` 424 with its `disabled`, `GroupField`
  291, `Check` 348, `CheckboxField` 614 with `extraErrors`), briefs 68 (GQ.1 to GQ.13) and 75 (AT.1 to
  AT.11), whose patterns this brief follows.
- `fe/DESIGN.md` 5.2: Switch (written at once), Field, Default box, Unit, Hint, Error (the marks on
  the control that takes the focus; a field no control of which can take the focus focuses the
  switch that enables it), Disabled controls stay readable, Dependent field ("disabled, value kept and
  written"), Several fields, one write.

## 0. Before this brief can be built (for the coordinator)

1. **A live defect this slice must fix first (KA.1), and which may ship on its own before the rest.**
   The real bff sends each figure's `value` as a string (`"16"`, see above); `figuresOf` refuses any
   `value` that is not a number (`GatewayBindSection.tsx` 276 to 280, and
   `SettingsGatewayTtl75.test.tsx` 176 pins that refusal; `fe/ux/stub.py` 511 and `fe/src/test/bff.ts`
   send numbers, so nothing caught it). So on a node whose `gateway.ini` holds **any** limit line
   (written by `pai node set gateway --in-flight 8`, or by this page's own Save), Settings > Gateway's
   read fails (`SettingsGateway.tsx` 102 to 109), and so does the read-back after a Save
   (`readBack` 487). Only a file with no limit line reads today. Not checked on the node itself
   (it needs a signed-in session); the bff test above is the evidence.
2. GQ7b is built (3f50120c): the row carries the four members and the PUT takes them. Nothing waits.
3. The row carries no bounds and no default (as for the five limits, 68 GQ.2): the page keeps them as
   constants, and the manager checks again.

## 1. Decisions (designer's, with the reason)

**1a. A checkbox "On", not a Switch.** The request says "a switch". `fe/DESIGN.md` 5.2 defines a
Switch as "an on/off state written at once"; the same page's first control is such a Switch (the
gateway on or off, brief 58), which writes the moment it is clicked. A keepalive Switch that waits
for Save would look the same and behave otherwise, a few hundred pixels lower on the same page
(preference: one look, one behaviour; [3.2.4 Consistent Identification](https://www.w3.org/TR/WCAG22/#consistent-identification)
asks the converse, same function same name, so this is a preference, not a requirement). The
keepalive's state is part of the one Save, so it is a native checkbox with its own text "On", like
every other control of the section. `fe/DESIGN.md` gains the rule (section 6).

**1b. The Default box on the switch too**, as asked and as the five limits have it: ticked, the line
is absent (the gateway's default, on); the "On" checkbox is then disabled and shows the state in use.
It is the only way to remove a `Keepalive` line from the page (what `pai node set gateway
--keepalive default` does), so a file returns to "whatever the framework ships".

**1c. The three figures stay visible and are disabled while keepalive is off** (the request; and
`fe/DESIGN.md`'s Dependent field rule: "disabled, value kept and written"). Not hidden: three rows
are short, the figures are worth seeing when deciding to turn it back on, and hiding is reserved for
tall groups (the n-gram exception, brief 43). Native `disabled` (not `aria-disabled`): the boxes
leave the Tab order, as every Dependent field does, and their About toggles stay operable.

**1d. Seconds, as the API.** No conversion (unlike brief 75's minutes): 10 to 7200 is read as
seconds without effort, and `pai node show` prints seconds.

**1e. One derived line, the time to notice a vanished peer** (proposed beyond the request, as the
memory line under Body size does for two figures). The three figures only make sense together: the
interval and the count do nothing on a healthy connection and only time the death of a silent peer
(`ARCHITECTURE.md`, tcp(7)). One `p.intro` after the count field says the result in seconds, so the
administrator sees what a change does without the formula. Same mechanics as the memory line: in the
three inputs' descriptions, no live region. The coordinator may drop KA.10 without touching the rest.

**1f. No subheading.** Four fields under one `h2` with the five limits; the shared word "Keepalive"
at the start of each label groups them, and the CLI uses the same words. A `h3` would be the
section's only one (preference: the smallest change that reads).

**Correction to the request:** "about 70 s with the defaults" is 60 s: idle 30 + interval 10 x count
3 (`ARCHITECTURE.md` (1), "dropped about 60 s after its last byte"; tcp(7) defines `TCP_KEEPCNT` as
the probes sent before the connection is dropped,
https://man7.org/linux/man-pages/man7/tcp.7.html).

## 2. What the user sees

Settings > Gateway, Address and limits, 1280 px, the end of the section:

```
Conversation stickiness    About  [x] default [   60 ] min
Keepalive                  About  [x] default [x] On
Keepalive idle time        About  [x] default [   30 ] s
Keepalive probe interval   About  [x] default [   10 ] s
Keepalive probe count      About  [x] default [    3 ] probes
                           A client or instance that vanished without closing is noticed about 60 s after its last byte (idle time + interval x count).
                           The gateway is running: saving restarts it, ... (only while it runs)
                           (Save and restart gateway)
```

With keepalive off (the Default box unticked and "On" unchecked), the three rows below it are drawn
disabled (flat, dashed, hatched, `--muted` values: `fe/DESIGN.md` "Disabled looks different"), their
values still shown, and the derived line reads `settings-gateway-keepalive-time-off`.

At 320 px: each label above its controls, as every Field; Default box, input (`4rem` basis, at most
`10ch`) and unit on one line, `probes` included; the keepalive row's two checkboxes on one line.
At 200 % text the same, a label wrapping on two lines at most. No sideways scroll.

## 3. Criteria

- **77 KA.1, figures read as the API sends them (the live defect, section 0.1).** `figuresOf` accepts
  a figure's `value` as `null`, absent, a number, or a string. A string of whole digits reads as its
  number (`"7200"` as 7200: AT.3 and AT.4's minute logic, `sentFigures`, the clash line and every
  comparison see the number). Any other string (a hand-edited line the manager refuses, the row's
  `reason` then set) loads the field unticked with the input holding the string as written, and it counts as changed (the existing GQ.6 rule), so Save can run its check and refuse it;
  the save's check (GQ.6) marks it `field-error-number` at the next Save, since every unticked box
  is checked. `effective` must still be a number. Applies to the nine figures alike. Tests: a row
  with `"48"` loads `48` unticked; `affinityTtl` `"90"` shows `2` and the exact line (AT.4); a save
  of another field sends no figure from a clean `"48"`; `"abc"` loads `abc` and blocks the Save with
  the number error. `SettingsGatewayTtl75.test.tsx` 176 (a string value fails the read) changes to
  "`'x'` loads as written". ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value): the value shown
  is the file's.)
- **77 KA.2, the read.** `figuresOf` requires the four new members as it requires the five: a
  `gateway` row without one of them, a `keepalive` whose `effective` is not a boolean or whose
  `value` is not a boolean, `null` or absent, or a figure shaped as KA.1 refuses, fails the page's
  read (68 GQ.1's rule). A test per shape (member missing, `keepalive.effective` `"true"`,
  `keepalive.value` `1`).
- **77 KA.3, the fields and their order.** After brief 75's stickiness field and its exact line,
  before the derived line (KA.10) and the restart note (68 GQ.4), in this order:
  1. `fieldset` legend `settings-gateway-keepalive` ("Keepalive") with its About
     (`settings-gateway-keepalive-hint`), a Default box `#gateway-settings-keepalive-box`
     (`field-default`), then a checkbox `#gateway-settings-keepalive-control` whose own text is
     `settings-gateway-keepalive-on` ("On"). Composed of `GroupField` and two `Check`s, or
     `DefaultBoxField` taught a checkbox control; no new visual component.
  2. `DefaultBoxField` `#gateway-settings-keepalive-idle`, label `settings-gateway-keepalive-idle`,
     hint `settings-gateway-keepalive-idle-hint`, numeric, unit literal `s`.
  3. `#gateway-settings-keepalive-interval`, label `settings-gateway-keepalive-interval`, hint
     `settings-gateway-keepalive-interval-hint`, numeric, unit `s`.
  4. `#gateway-settings-keepalive-count`, label `settings-gateway-keepalive-count`, hint
     `settings-gateway-keepalive-count-hint`, numeric, unit `settings-gateway-unit-probes`
     ("probes", a word, so a string as `settings-gateway-unit-requests` is).

  Each unit's id first in its input's `aria-describedby` (`fe/DESIGN.md` Units). In code: `FIGURE_IDS`
  `keepalive-idle`, `keepalive-interval`, `keepalive-count`; `FIGURE_BOUNDS` `{10, 7200}`, `{1, 300}`,
  `{1, 127}`; the names after `affinityTtl` in `FIGURE_NAMES`, the switch kept apart since it is not
  a figure. ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions))
- **77 KA.4, loaded.** Switch: `value` null or absent: the box ticked, "On" disabled, `checked` =
  `effective`; `value` a boolean: the box unticked, "On" enabled, `checked` = `value`. Unticking the
  box keeps "On" as it showed (Default box rule: ticking by mistake loses nothing); ticking it again
  shows `effective`. The three figures load as the five do (`figState`: ticked showing `effective`, **[Superseded: a ticked field shows its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]** (The three figures; "On" is unchanged.)
  or unticked holding the line), no conversion.
- **77 KA.5, off disables the three.** The page's keepalive state is `effective` while the box is
  ticked, else "On"'s `checked`. While it is off, each of the three fields is rendered with
  `DefaultBoxField`'s `disabled`: its Default box and its input both carry native `disabled`, keep
  the state and text they held, and are drawn as `fe/DESIGN.md` "Disabled looks different"; their
  About toggles stay enabled. Turning it on enables them with the same state and text. The change
  moves no focus and announces nothing (the hint says it;
  [3.2.2](https://www.w3.org/TR/WCAG22/#on-input): a change of state, not of context). A test: load
  `value: false` with idle `"120"`: the idle box and input are disabled and the input shows `120`;
  check "On": both enabled, still `120`.
- **77 KA.6, dirty and what is sent** (68 GQ.5 extended). The switch is dirty when the box differs
  from the loaded state, or, unticked, `checked` differs from the loaded `checked`. The PUT's value
  holds `keepalive` only when dirty: `null` when the box is now ticked over a loaded line, else the
  JSON boolean `checked`. The three figures as the five: only when dirty, `null` or the number, never
  converted. **A figure edited while keepalive is off is still sent** (Dependent field: "value kept
  and written"; the manager judges it anyway, `ARCHITECTURE.md` (1)). The unsaved-changes guard and
  Save's `aria-disabled` count the four. Tests: untick the switch's box and uncheck "On": the body's
  value is `{keepalive: false}` alone; tick it back over a loaded `false`: `{keepalive: null}`; type
  `45` in the idle field: `{keepaliveIdle: 45}`.
- **77 KA.7, the page's check** (68 GQ.6's order, the three after `affinityTtl`). Unticked and empty:
  `field-error-required`; not a whole number within the bounds: `field-error-number` with the
  bounds (`10`, `7200`; `1`, `300`; `1`, `127`). The error under the field, the section's alert
  `save-invalid`, nothing sent. The focus: the field's input when it is enabled (its marks there,
  as AT.6); **when the field is disabled because keepalive is off**, the marks stay on its input
  and the focus goes to "On", whose `aria-describedby` gains that field's error id after its own
  descriptions (`fe/DESIGN.md` Error: "the switch that enables the field"; `CheckboxField`'s
  `extraErrors`). The check runs on a disabled field too (KA.6 sends it). Test: untick idle's box,
  type `5`, uncheck "On" (box unticked first), Save: idle's error shows, "On" focused, its
  description holding the error. ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion),
  [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order))
- **77 KA.8, the refusal (422).** `field` `keepaliveIdle`, `keepaliveInterval`, `keepaliveCount`:
  the error `api-gateway-keepalive-idle-invalid` (`-interval-`, `-count-`) under its field, `{0}`
  the refused value as the server sent it, focus as KA.7, nothing saved, the other fields as left
  (68 GQ.8). `field` `keepalive` (`gateway-keepalive-invalid`, not reachable from the page, which
  sends only booleans): `api-gateway-keepalive-invalid` under the switch's field, the focus and the
  marks on "On" when it is enabled, else on the Default box (`fe/DESIGN.md` Error, Default box
  ticked). One `FIGURE_REFUSAL` entry each for the three, one for the switch.
- **77 KA.9, changed elsewhere (409).** As 68 GQ.9 and `figureClash`: under each edited field that
  changed elsewhere, the Clash line `field-changed-elsewhere` with the fresh value (a figure: its
  number and unit, `45 s`, `5 probes`; the switch: `option-on` or `option-off`, "on"/"off"), or
  `field-changed-elsewhere-unset` when the fresh row has no line; "Use this value"
  (`field-use-elsewhere-for` with the field's label) takes the fresh state as KA.4 loads it. An
  unedited field takes the fresh value silently, the three figures' disabled state following the
  fresh switch.
- **77 KA.10, the time to notice a vanished peer** (decision 1e). One `p.intro`
  `#gateway-settings-keepalive-time` after the count field, before the restart note, in the three
  figure inputs' `aria-describedby` after their unit (as the memory line, `sectionNoteId`), no live
  region. Keepalive on and the three figures readable (ticked: `effective`; unticked: a whole number **[Superseded: a ticked field counts its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
  within the bounds, `figValue`'s rule): `settings-gateway-keepalive-time` with `{0}` =
  idle + interval x count (`60` with the defaults; `120`, `15`, `5` give `195`). On and a figure not
  readable: `settings-gateway-keepalive-time-incomplete`. Off: `settings-gateway-keepalive-time-off`.
  It follows typing, as the memory line does.
- **77 KA.11, saving, saved, the intro.** Nothing new in the save: 68 GQ.7's status texts and
  read-back, GQ.10's failures, after the read-back the four show the saved row as KA.4 loads it; the
  restart note (68 GQ.4) already tells that a Save restarts a running gateway, which is when the new
  figures reach the sockets. `settings-gateway-settings-intro` changes to the text in section 5.
- **77 KA.12, the UX check** passes with section 8's states: axe clean (the disabled fields
  included), no sideways scroll, three engines, 1280 and 320 px, light and dark; the review measures
  Default box, input and `probes` on one line at 320 px and at 200 % text, and the keepalive row's
  two checkboxes centred on one line.

Clicks from the Overview: Settings > Gateway (1, the nav), untick default and uncheck On (2, 3), Save
(4); as the five limits, one more for the second checkbox.

## 4. States

| State | What shows | Key |
| --- | --- | --- |
| Loading, read failed, Read again | as brief 68 section 4: the section is absent until read; a failed read is the page's own failure with Read again; nothing new | as today |
| Gateway not installed | the section is absent (68 section 4); the four fields with it | as today |
| Gateway installed, stopped | the four fields; Save reads `settings-gateway-settings-save`, no restart note; a Save writes the file, the figures apply at the gateway's next start | as today |
| Gateway running | Save reads `settings-gateway-settings-save-restart` and the restart note shows | as today |
| Default (no lines) | the four boxes ticked; "On" disabled and checked; 30, 10, 3 disabled under their ticked boxes; the line: 60 s | `field-default`, `settings-gateway-keepalive-time` |
| Set, on | box unticked, "On" checked, the figures as set | |
| Off (line `false`) | "On" unchecked; the three fields disabled with their values; the off line | `settings-gateway-keepalive-time-off` |
| A figure line the manager refuses (`"abc"`) | KA.1: shown as written, unticked, flagged at Save | `field-error-number` |
| Check failed | error under the field, alert, focus (KA.7) | `field-error-required`, `field-error-number`, `save-invalid` |
| Refused 422 | error under the field (KA.8) | `api-gateway-keepalive-*-invalid` |
| 409 | Clash line under each edited field changed elsewhere | `field-changed-elsewhere`, `-unset`, `field-use-elsewhere-for` |
| Saving, saved, restart failed, other failures | as 68 GQ.7, GQ.10 | as today |

Nothing on the page waits on anything new: the four are part of the read the page already makes.

## 5. Strings (`fe/src/strings/en_US.json`, English only)

New:

| Key | English |
| --- | --- |
| `settings-gateway-keepalive` | Keepalive |
| `settings-gateway-keepalive-hint` | Sends a small probe on a connection that has been silent for a while, so a firewall or NAT between a client and the gateway, or between the gateway and an instance, does not forget the connection during a long silence, such as a long prompt being read. It also notices a client or instance that vanished without closing the connection, and frees its place. It applies to client and instance connections alike. A proxy that ends the connection (an HTTP reverse proxy) has its own idle timeout, which these probes do not reset.\nOff sends no probe; the three figures below are kept for when it is on again.\nDefault: on. |
| `settings-gateway-keepalive-on` | On |
| `settings-gateway-keepalive-idle` | Keepalive idle time |
| `settings-gateway-keepalive-idle-hint` | How long a connection stays silent before the first probe. Keep it below the shortest idle timeout of the firewalls and NATs on the path. A shorter time sends more probes, each a few bytes.\nDefault: 30 s. From 10 to 7200 s. |
| `settings-gateway-keepalive-interval` | Keepalive probe interval |
| `settings-gateway-keepalive-interval-hint` | How long to wait for an answer to a probe before sending the next one.\nDefault: 10 s. From 1 to 300 s. |
| `settings-gateway-keepalive-count` | Keepalive probe count |
| `settings-gateway-keepalive-count-hint` | How many probes in a row may go unanswered before the connection is closed. 1 closes it on a single lost probe, which a busy network can cause; 3 or more is safer.\nDefault: 3. From 1 to 127. |
| `settings-gateway-unit-probes` | probes |
| `settings-gateway-keepalive-time` | A client or instance that vanished without closing is noticed about {0} s after its last byte (idle time + interval x count). |
| `settings-gateway-keepalive-time-incomplete` | How soon a vanished client or instance is noticed: shown once the three keepalive figures hold valid numbers. |
| `settings-gateway-keepalive-time-off` | Keepalive is off: a client or instance that vanished without closing is noticed only when a write to it fails, or after an hour with no byte. |
| `api-gateway-keepalive-invalid` | Keepalive is on or off ({0} was refused). |
| `api-gateway-keepalive-idle-invalid` | Enter a whole number of seconds from 10 to 7200 ({0} was refused). |
| `api-gateway-keepalive-interval-invalid` | Enter a whole number of seconds from 1 to 300 ({0} was refused). |
| `api-gateway-keepalive-count-invalid` | Enter a whole number of probes from 1 to 127 ({0} was refused). |

Changed:

| Key | English |
| --- | --- |
| `settings-gateway-settings-intro` | Where the gateway listens, how many requests it takes on, how long it keeps a conversation on one instance and how it keeps idle connections alive. One Save writes them together. |

Reused unchanged: `field-default`, `field-error-required`, `field-error-number`, `save-invalid`,
`field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere`,
`field-use-elsewhere-for`, `option-on`, `option-off`, and every 68 GQ status text. The unit `s` is a
literal in the code, as for Queue wait. "Instance", not "backend": the page's word (brief 75). The
"an hour" of the off line is the relay's 3600 s silence limit (`ARCHITECTURE.md` "The relay",
Limits), a design figure; if it changes, the line changes with it.

## 6. Changes to `fe/DESIGN.md` (made with this brief)

- 5.2 **Switch**: a boolean that a Save writes (with other fields) is a checkbox with its own text
  ("On"), never a Switch, even on a page that has one: a Switch writes at once.
- 5.2 **Default box**: over a boolean, the box sits before that checkbox; ticked, the checkbox is
  disabled and shows the state in use.
- 2.1 the Settings > Gateway row names the Address and limits section and this brief.

## 7. Accessibility (WCAG 2.2 AA), beyond the criteria's citations

- Name, role, state: each field a `fieldset` named by its legend; "On" a native checkbox, its state
  in `checked`, read as "Keepalive, group; On, checkbox, checked" (words vary by screen reader, not
  measured); the Default box a native checkbox
  ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- Disabled fields: native `disabled`, exposed as unavailable with their values, out of the Tab
  order; their values in `--muted` (5.55:1 light, 6.45:1 dark on `--surface`, `fe/DESIGN.md`), above
  [1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum), which exempts inactive controls anyway;
  the dashed border carries the state without colour
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- Keyboard and focus order (Tab), keepalive on: after the stickiness input, Keepalive's About, its
  Default box, "On", then for each figure its About, its box, its input, then Save. Keepalive off:
  the three About toggles stay in the order, the boxes and inputs leave it. Space toggles each
  checkbox. ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard),
  [2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). No sticky bar on this page, so
  [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum) holds as today.
- Units and the derived line in each input's description
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); no live region for the line, which
  follows the user's own typing ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) asks none).
- Reflow at 320 px, text at 200 %, text spacing
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text),
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)); targets as the neighbours (40 px controls,
  the checkbox's 24 px label, [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- Light and dark, forced colours: no new token or colour; the disabled drawing and the checkbox are
  the existing ones.

## 8. Tests and the UX check

Today's tests that change:
- `fe/src/SettingsGatewayTtl75.test.tsx` 176: a string `value` no longer fails the read (KA.1).
- `fe/src/SettingsGatewayLimits68.test.tsx`: any test listing the section's fieldsets, `FIGURE_NAMES`
  or the focus order after the stickiness field gains the four. The PUT bodies it pins stay (an
  untouched field is not sent).
- `fe/src/test/bff.ts` ~3338: the `gateway` row fixture gains `keepalive: {value: null, effective:
  true}`, `keepaliveIdle: {effective: 30}`, `keepaliveInterval: {effective: 10}`,
  `keepaliveCount: {effective: 3}`.
- `fe/src/SettingsGatewayOpen68.test.tsx`, `SettingsSystemGateway36b.test.tsx`: only if they build the
  row by hand (a row without the four now fails the read, KA.2).

The stub (`fe/ux/stub.py`):
- The default `gateway` row gains the four members as the fixture above.
- **`gwrow=set` and `gwrow=odd` send each `value` as a string** (`"48"`, `"7200"`, `"90"`), as the
  bff does, so the UX check covers KA.1; `gwrow=set` also gives `keepalive` `{value: true, effective:
  true}`, idle `"120"`, interval `"15"`, count `"5"` (effective the numbers).
- New `gwrow=kaoff`: as `set` with `keepalive` `{value: false, effective: false}`.
- `gqput=kaidle`: 422 `{key: "gateway-keepalive-idle-invalid", args: ["9"], field: "keepaliveIdle"}`.
- The PUT's stored lines (`GATEWAY_FIGS_STORED`, line ~2215) take the four members, read back as
  the row's `value` (strings for the figures, the boolean for the switch).

States in `fe/ux/check.js`:
- `settings-gateway-settings` gains `#gateway-settings-keepalive-box:checked`,
  `#gateway-settings-keepalive-control:checked[disabled]`, `#gateway-settings-keepalive-idle-control[value="30"]`
  and `#gateway-settings-keepalive-time` holding `60`.
- `settings-gateway-settings-set` gains the box unticked, "On" checked and enabled, the values 120,
  15, 5, the line holding `195`, and `#gateway-settings-in-flight-control[value="48"]` (KA.1).
- New `settings-gateway-keepalive-off` (`gwrow=kaoff`): "On" unchecked;
  `#gateway-settings-keepalive-idle-control[disabled][value="120"]` and its box disabled; the off
  line. Shot at 1280 and 320 px for the disabled drawing.
- New `settings-gateway-keepalive-check`: untick the idle box, type `5`, Save: the error under idle,
  the alert, focus on the idle input.
- New `settings-gateway-keepalive-check-off`: untick the keepalive box, untick the idle box, type
  `5`, uncheck "On", Save: idle's error shown, focus on `#gateway-settings-keepalive-control`.
- New `settings-gateway-keepalive-refused` (`gqput=kaidle`): untick the idle box, type `20`, Save:
  `api-gateway-keepalive-idle-invalid` with `9` under the idle field.

## 9. Out of scope

- A set per direction (client and instance apart): `ARCHITECTURE.md` option B, waiting for the
  user's answer (section 10).
- The row's `reason` (a refused line in `gateway.ini`) shown as a notice on the page: today the page
  ignores the gateway row's `reason`; KA.1 only makes a refused figure line visible in its field. A
  refused `Keepalive` line (no boolean) reads as `value` null, so the switch shows Default ticked
  and the bad line stays in the file until another Save writes `keepalive`; worth a later notice for
  the whole row.
- Reading bounds and defaults from the row (for all nine at once, 75 section 0.3).
- Windows' fixed count of 10 before Windows 10 1703: the gateway has no Windows package until GW8;
  the count hint gains the sentence then.
- Keepalive on the bff's own listener and on step 14's links (`ARCHITECTURE.md` (3)).

## 10. Questions only the user can answer

1. **One set for both directions** (as the architect read your answers) or a set per direction?
   Recommended: one set; a firewall on one side only is rare, and the page stays at four fields.
2. **"On" as a checkbox under Save rather than a Switch** (decision 1a). Recommended: the checkbox,
   since the page's Switch writes at once and this one would not.
3. **The derived line** (KA.10: "noticed about 60 s after its last byte"). Recommended: keep it; it
   is what the three figures add up to, and the coordinator can drop it alone.
