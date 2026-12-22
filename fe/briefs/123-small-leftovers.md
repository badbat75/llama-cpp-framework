# Brief 123: the small web UI leftovers of PLAN.md, triaged (steps 31, 33, 13e, 13f, 19)

The user asked to finish these steps (2026-12-22) and is away, so this brief decides. Every web UI leftover was checked
against the working tree of 2026-12-23 (HEAD 89087992 plus brief 122's uncommitted work), by reading the code and by
rendering a scratch build with the UX stub, in Chromium only, at 1280 and 320 px, at 100 % and 200 % text. What is built is
section A, what is dropped section B, what to build section C: three slices, each at most half a day (an estimate).
Criteria are `SL123.n`; `fe/src` and `fe/ux` use that prefix nowhere yet.

## Slices, the most useful first

| Slice | Criteria | Files the coder touches |
|---|---|---|
| **123a** Models folder: who a move leaves behind | SL123.1 to .6 | `fe/src/SettingsSystem.tsx`, `fe/src/SaveSection.tsx`, `fe/src/strings/en_US.json` |
| **123b** Model profile page: no contradictory advice | SL123.7 to .10 | `fe/src/ModelProfilePage.tsx`, `fe/src/index.css`, `fe/src/strings/en_US.json` |
| **123c** Gateway page: the Save where its fields are, a URL that reads | SL123.11 to .15 | `fe/src/GatewayBindSection.tsx`, `fe/src/SettingsGateway.tsx`, `fe/src/index.css` |

Each is built and tested alone. 123b and 123c both edit `index.css`, in different places. 123b waits for brief 122's change
of `ModelProfilePage.tsx` to be committed. No slice needs a manager or bff change, a new component or a token.

---

## A. Already done, or moot

| # | Leftover | Where it is now |
|---|---|---|
| A1 | 31: a UX state with the names unread on a configuration page | state `configuration-names-failed` in `fe/ux/check.js` (FU120.8) |
| A2 | 33: "Show log" on the state line | FU120.6, probe `show-log-on-state-line` |
| A3 | 33: "Save address" under its controls; 13f NS4c: the Address section's Save | FU120.7, `InstanceAddress.tsx` ~700; measured x 552 at 1280 px |
| A4 | 13e: the clash value breaks after `/`, `-`, `_`, `=` | `ElsewhereValue`, `Field.tsx` 136 (80.4a) |
| A5 | 13e: Browse beside its combobox from 1024 px | ruled "keep it under" by brief 80 (80.4b) |
| A6 | 66b: address line under its name, rows 8 px apart, the save verb named by its section | `.check-list.devices-rows`; "Save folder", "Save range", "Move web UI…", "Save gateway settings" |
| A7 | 66d: the checkbox's centre on its name's | FU120.1, probe `choice-centred` |
| A8 | 66d: the Gateway page's Address sentence in the body font | that row left the page (68 GQ.1) |
| A9 | 66g: Save `aria-disabled` while clean or saving | `GatewayBindSection.tsx` ~2168 |
| A10 | 66g: the "it restarts" line ends after the head's restart | 56 RO.14, `sentRuns` in `InstancePage.tsx`; the text `instance-bind-saved-restarting` no longer exists |
| A11 | 66e: `scroll-margin-block` on `.section-save` | `index.css`, `.section-save` |
| A12 | 66a: `bind-interface-unknown` marks the box its argument names | pinned in `BindChoiceWeb66b.test.tsx` ~807 |
| A13 | Settings > Gateway's Address row "port N on ...", and the `settings-bind-legacy` Notice | the row is gone; the Notice is in `GatewayBindSection.tsx` ~1870 |
| A14 | M6Af: `ProbeLoading`'s status mounts empty; the probe rows under a heading, each GPU named once | `NodePage.tsx` ~532 and ~695 (the Usage section holds the status); one "GPUs" heading |
| A15 | The node page's "GiB free" is the probe's stale moment | live "used of" figures from `/api/node/metrics` (brief 79); a probe figure says it is not live |
| A16 | LV7: the charts of a row share a baseline | rendered: they do |
| A17 | GK2c: the created line's `time` on one line, the shown-once panel's buttons, the key boxed | `GatewayKeys.tsx` ~755 to 800, `index.css` ~3150 |
| A18 | GL2: the poll's sentence hidden to the eye beside the note | 80.1 |
| A19 | Stale line: state word and dot muted, the instance page's Notice capped | 80.2a, 80.2b; probe `staleMuted` |
| A20 | NS4c: the focused Default box has no `aria-invalid` | `DefaultBoxField`: the ticked box takes the marks (DESIGN 5.2) |
| A21 | NS4c and 57: the loopback note describes the saved value after a refusal or beside the confirm | the reach line follows the choice live (brief 66) |
| A22 | 56: a Save bar taller than the viewport hides its top | static below 31.98rem of height; measured at 320 px: static at 256 and 400 px; at 568 px the tallest bar met (436 px) fits |
| A23 | 56: the names in the closing paragraph as links | brief 118, part A |
| A24 | Brief 76, bugs 1, 2 and 3 | `BindLine` in `ServerForm.tsx` 1440; `.assets .field-control`; `fe/ux/obscured.js`. No sideways scroll on `server-profile` at 320 px, 200 % |
| A25 | Brief 47: "Not saved: correct the marked fields." stays with no mark | 80.3, `SaveBar.tsx` 183 |
| A26 | CM7e: the picker's box scrolled in view, a geometry state that picks a drafter, shorter dropped-download texts | `focusControl` (`formFocus.ts`); `model-profile-picker-drafter`; the texts are two sentences each |
| A27 | CM7g: every save-refusal focus clears the Save bar | `focusControl` on every such path of `ModelProfilePage.tsx`; MP121.18 for Strata rows |
| A28 | 19: the list error named twice by the group's `aria-describedby` | `OptionalPicker.tsx` names no list error in the group any more |
| A29 | 19: the UX state `model-profile-repo-rebased` with a no-op click | the state no longer exists |
| A30 | 19: a file reached from another saved source starts empty | the repo source is gone (brief 49): one file source |

## B. Dropped, or left to another list

Dropped, one reason each:

| # | Leftover | Why |
|---|---|---|
| B1 | 33: `useLayoutEffect` for `serverNow` / `runsNow` | no test can drive the window, and no user has met it; the next read shows the right profile |
| B2 | 33: what a switch brings, beside the select (90.22, brief 120's FU120.9, never built) | the names are the user's own, the profile's page is one link away, and a switch back is one press |
| B3 | 33: the instance page's section order | dropped by brief 120 already |
| B4 | 33: brief 89's three lines at 320 px, "No instance" wrapping | dropped by brief 120 already |
| B5 | 33: the repeated name, a fixed Model column, the Placement line's last two parts | dropped by brief 120 already |
| B6 | 65 7.3: the models folder's free space | needs a new bff field; not worth one here |
| B7 | 32: the engine line smaller at 320 px | reads well as it is |
| B8 | 32: a narrower Engines column at 1280 px | the row has the room |
| B9 | 32: "each engine's default" with llama.cpp alone | true as it stands, and it stays true when Strata is added |
| B10 | 32: Reasoning effort's default inline | same words, one line lower |
| B11 | 32: "Remove from Strata" as the confirm's verb | the question right above names the engine |
| B12 | 32: the prepare card's last two lines joined | two facts, both true |
| B13 | 66d: each `--flag value` pair unbroken in the moved panel | the command reads and copies the same |
| B14 | 66d: a shorter move question beside a Notice | a rare, serious step: words are welcome |
| B15 | BL6p: a refusal right after a Dynamic move names the old port | a window of one read; the list corrects it |
| B16 | BL7 `bindMoved` | marked optional; nobody asked |
| B17 | DV2c: the note at 1280 px | a preference, never measured as a defect |
| B18 | BLs: the "srv start:" prefix off the tile | the engine's own line, kept whole so it can be searched for |
| B19 | LV7: borders on pills, space between log lines, message spacing, skeleton height, the download alert's place | five preferences; the current pill is marked by fill, weight and `aria-current` |
| B20 | GQ2c: a reason for an unreadable `gateway.ini` | needs a manager reason; a gateway that fails on it already points to its journal |
| B21 | The gateway's client address on the node page | the Gateway page shows it, one click away in the menu |
| B22 | 56: the Delete tip under a still pointer, the blank status area, the late 2xx after a failed click | seen by no user; each clears at the next move or click |
| B23 | LO3: a shared CopyValue, Copy on the moved panel | the panel's text can be selected; joining three working copies is refactoring |
| B24 | LO1: Read again and Copy this page on one row at 320 px | one row saved |
| B25 | A code surface for the moved panel's command | a preference |
| B26 | CM7e: `--space-3` above the held-key notice, the bar's bottom edge | a preference on a state only an old download key reaches |
| B27 | CM7: a 504 start's early focus, a late Cancel refusal clearing Discard's busy | narrow timing, no loss |
| B28 | DW6: the no-break space, a shorter warning on phones | a preference for a rarely shown warning; not measured here |
| B29 | 19: a kept plain draft whose spec-type names a drafter; shorter kept lines; rows by base name; the Drafter row in words | an old profile's state and three preferences |
| B30 | 19: "Drafter file" as the draft's file label | brief 39 (DL1.1) chose the short visible words; the accessible name is already "Draft model file" |
| B31 | Briefs 58, 60 and 66 describe retired texts | briefs are records of their day; `fe/DESIGN.md` and the code are what binds |

**Not mine** (no page changes): NS6w, NS8, BL3d, BLs6 (Windows); BL4d, BL5's and 66e's pins, the flaky tests, the
`index.css` and `ServerForm.tsx` comments, DV1 and BLs1's live checks, BLs3's masking, LV2g, M3b, LV5, LV8a, M7b's shim,
the architecture diagrams, GQ1a's doc note, SL1's test, `pai node set --bind`, 19's R (a real load), CM's Rust items and the
fe refusal branches brief 49 made unreachable. The questions the plan leaves "open to the user" are in "Choices".

---

## C. To build

## 123a. Models folder: who a move leaves behind

On 2026-12-16 the user moved the models folder on this node and every model profile kept its old path (PLAN.md, "Found
2026-12-16"). Settings > System warns only in general, and the saved sentence says "pick each file's new path in its
profile" without saying which. `GET /api/profiles/model` already gives each row's `model` path
(`api-contract.md`), so the page can name them with no new route. The projector and draft paths are not in the row: the
line speaks of the model file only.

- **SL123.1 The line.** On `#/settings/system`, when the folder can be saved here (`readOnly` is not true), the page also
  sends one `GET /api/profiles/model`. When at least one row's model file is outside the folder in use, a
  `p.intro#settings-models-dir-outside` stands directly after the folder's fieldset:
  - one: "1 model profile names a model file outside /srv/models: Swift-Qwen4."
  - more: "3 model profiles name a model file outside /srv/models: A, B, C."

  The path is in a `span.mono`. Each name is a link to that profile's page (`modelProfileHref`), named as the Model
  profiles list names it, in the reply's order, separated by ", ". None is cut or counted away.
- **SL123.2 Outside.** The folder is the row's `effective` value. A path is inside when it starts with that folder followed
  by a `/` (a trailing `/` on the folder is ignored). So with `/srv/models`, `/srv/models/a.gguf` is inside, while
  `/srv/models-old/a.gguf` and `/m/a.gguf` are outside. A row whose `model` is empty or does not start with `/` is not
  counted. The comparison is of the text: a path that reaches the folder through a link counts as outside (accepted).
- **SL123.3 It follows the folder in use, not the typing.** While another path is typed the line does not change. After a
  save, or a clash, whose read gives a new `effective`, it is computed again against that value, with no second read of
  the profiles.
- **SL123.4 Quiet when it does not know.** No line while the read runs, after it failed (any status or a network failure),
  when `effective` is null, and when nothing is outside. A failed read shows no alert and does not hold back the folder's
  section. The line is not a live region: the saved sentence, a status already, points to it.
- **SL123.5 The busy alert's link.** The 409 `node-models-dir-busy` alert keeps its words, "Model profiles" in them being a
  link to `#/profiles/model` with `target="_blank" rel="noopener noreferrer"`: the typed folder is unsaved and the alert
  asks to save again, so the page must stay (the pattern of `ModelSource.tsx`'s account link). The link is inside the
  `role="alert"`, no focus moves, and the value stays.
- **SL123.6 Tab order.** The box, the folder, Save folder, the alert's link when shown, then the line's links.

| Key | English |
|---|---|
| `settings-models-dir-outside-one` (new) | 1 model profile names a model file outside {0}: {1}. |
| `settings-models-dir-outside` (new) | {0} model profiles name a model file outside {1}: {2}. |
| `api-node-models-dir-busy` (changed) | A download is running, and the folder cannot change until it ends. Wait for it, or cancel it in the Download panel of the {0} page, then save again. |

`{0}` of the busy text is `nav-model-profiles`.

Accessibility: [2.4.4 Link Purpose](https://www.w3.org/TR/WCAG22/#link-purpose-in-context) (each link is a profile's name in
a sentence that says why), [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) (the alert as today),
[1.4.10](https://www.w3.org/TR/WCAG22/#reflow) (a long path or name wraps).

**Tests.** `SettingsModelsDirSave65.test.tsx`: its busy tests (~657 to 720) read `en('api-node-models-dir-busy')` whole and
now need the fill and an element-spanning match; any count of all requests there gains the new GET (count
`/api/settings` alone). `SettingsSystemGateway36b.test.tsx` and the other suites that open the page
(`DesignLeftovers39`, `NodeLink34`, `NodesMenu2`, `SettingsGatewayMenu62`, `GatewayNav78`) must pass unedited unless their
fake refuses an unknown GET. New tests: one per bullet of SL123.1 to .5.
**UX check.** `settings-system` also expects `#settings-models-dir-outside` with the stub's row "Qwen3-27B"
(`/m/qwen/...`); `settings-system-busy` expects the link in the alert. Only the check can show the wrapping at 320 px and
200 % text.

## 123b. Model profile page: no contradictory advice

- **SL123.7 A profile with no engine is not sent to an instance profile.** With both `forms` null and no configuration, the
  Used by section says "add it to one in Instance profiles", and the Notice right under it says no instance can serve it.
  The section then shows only `model-profile-used-by-none`, a `p.intro` with no link. A profile with at least one form
  keeps today's sentence and link; one with configurations keeps its table, form or no form.
- **SL123.8 The Notice links where it sends.** "Model profiles" in the no-engine Notice is a link to `#/profiles/model`, in
  the same tab (nothing can be unsaved there: the page has no Save bar). The icon stays beside the text: the words and the
  link are in one `span`, since the Notice is a flex row.
- **SL123.9 Room under "Downloaded from".** Below 45em the "On this page" button touches the origin row: measured 0.0 px at
  320 px. The space between the origin list's bottom and the button's top becomes `--space-3` (12 px, within 1 px), at
  100 % and 200 % text. A page with no origin row does not move, and nothing moves from 45em up.
- **SL123.10 The list's introduction speaks of more than one engine.** Since brief 121 a profile can have two engines;
  "Every instance of the profile's engine can serve it" is no longer right. New text below; same key, same place.

| Key | English |
|---|---|
| `model-profile-used-by-none` (new) | No instance profile serves this model. |
| `model-profile-no-engine-notice` (changed) | This model profile has no engine's settings, so no instance can serve it. Delete it from the {0} list. |
| `model-profiles-intro` (changed) | Each model profile is one model with its settings, for one engine or more. Instances of those engines can serve it. |

`{0}` is `nav-model-profiles`.

Accessibility: [2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context),
[3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions) (the instruction names a step that works). Tab order: the
Notice's link comes after the name's pencil and before Expand all.

**Tests.** `ModelProfileDocument121.test.tsx` ~771 (MP121.11) reads the Notice whole: it needs the fill and an
element-spanning match. `Shadows88c`, `Wording85a`, `ModelProfileUsedBy93` and `ModelProfilePageIP5` keep
`model-profile-placement-none` and pass unedited. `ModelProfiles.test.tsx` and `ModelProfilesFilter.test.tsx` read the
intro by its key and follow. New tests: SL123.7's three cases and SL123.8's `href`.
**UX check.** `model-profile-no-engine` also expects the link in the Notice and no `a` in the Used by section. SL123.9 is
geometry: only a probe can pin it, on `model-profile-origin` at 320 px, in the normal pass and in the text pass.

## 123c. Gateway page: the Save where its fields are, a URL that reads

- **SL123.11 The section's end sits in the control column.** From 45em up, "Save gateway settings" stands at x 288 while
  every field it saves is at x 552 (1280 px); on Network, System and the instance page Save is under its controls. The
  restart note, Save, the public confirm group, the status, the alert and Sign in go into one wrapper whose left edge is the
  controls' (`calc(min(15.5rem, 45%) + var(--space-4))`, the value the sheet already uses) and whose right edge is not past
  the section's introduction. Below 45em nothing changes. The DOM order, ids, classes, live regions and focus moves stay
  as they are.
  - Pinned at 1280 px: Save's left, and the note's and the confirm group's when shown, within 1 px of
    `#gateway-settings-port-control`'s left. At 320 px Save's left is the port field's.
- **SL123.12 The lines after a field end where the others end.** From 45em up, the line after Keepalive count runs to
  x 1240, 72 px past the page's other text. Every `p.intro` or `p.notice` directly after a `fieldset.field` ends no
  further right than the section's introduction (x 1168 at 1280 px, within 1 px).
- **SL123.13 The client base URL breaks at its separators.** At 320 px it reads `http://127.0.0.1:2360` / `0/v1`: the port
  is cut in two. The URL is rendered through `BindLine` (`BindChoice.tsx`: a `<wbr>` after `.`, `:` and `]`) and its span
  takes `word-break: normal`, `overflow-wrap: anywhere` staying for a name with no separator.
  - Unit: the span's `textContent` is the URL unchanged, with a `wbr` after each `.`, `:` and `]`. Copy and the selection
    fallback give the same URL.
  - Measured with the change injected (Chromium, 320 px): `http://127.0.0.1:` / `23600/v1`; the long IPv6 URL breaks at
    its groups; no sideways scroll at 100 % or 200 % text, at 320 and 1280 px. The port is on one line in all of them.
- **SL123.14 The keys table's heads line up with their cells.** The head's text starts 4 px right of its cells' (x 301
  against 297). `.gateway-keys th` joins the `padding: var(--space-2)` rule that `.gateway-keys td` and
  `.model-profiles th` are in. Pinned: the Name head's text and the first cell's text start within 1 px, at 1280 and
  320 px.
- **SL123.15 Nothing else moves**: brief 76's row (UB.4: the Copy button centred on the URL's first line) and the memory
  line's place stay.

Strings: none. Accessibility: [1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
[1.4.4](https://www.w3.org/TR/WCAG22/#resize-text); order and names are unchanged
([1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)). A `<wbr>` adds no character, so a screen reader and a copy
get the same text.

**Tests.** `GatewayCss77.test.ts` pins the control-column rule (KA3 2) and its message says the restart note stays at the
section's edge: the declaration stays, the message changes. `SettingsGatewayLimits68.test.tsx` (GQ.4: the note before
Save and in its description, Save's classes) and `SettingsGatewayClientUrl60.test.tsx` must pass unedited.
**UX check.** SL123.11, .12 and .14 are geometry: one new probe, on `settings-gateway-settings-running` (the note),
`settings-gateway-public-confirm` (the group) and `settings-gateway-keys-table`. SL123.13's lines are read on
`settings-gateway` and `settings-gateway-client-url-long` at 320 px, by the character rects: the characters after the last
`:` up to the `/` share one line. `gateway-client-url-row` stays as it is.

---

## Choices the user may want to reverse

1. **B2**: what a switch brings (the server profile and the number of configurations under "Profile in use") is dropped,
   though brief 120 specifies it (FU120.9).
2. **B6**: no free space of the models folder; it needs a bff field.
3. **B21**: the gateway's address stays off the node page.
4. **B19**: the log page's looks stay as they are.
5. **SL123.1**: the line counts the model file only, not the projector or the draft model.
6. Defaults the plan left open to the user, kept as built: the stale line after 15 s and its silent clearing (brief 63),
   the state word alone on the Gateway row, the note hidden while the section has edits, the Save button's jump when that
   note goes, and the recommended answers taken for briefs 66 and 71.

## `fe/DESIGN.md` at review

Two sentences: in "Value list", that a URL breaks after `.`, `:` and `]`; and where the sections that save are described,
that Save, its confirm and its status stand in the control column from 45em up, the Gateway section included.

## Out of scope

Steps 38 and 39, brief 122, Windows, and everything under "Not mine".
