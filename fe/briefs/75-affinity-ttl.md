# Brief 75: Settings > Gateway, the conversation stickiness time (GW5c)

One new field in the Address and limits section of `#/settings/gateway`
(`fe/src/GatewayBindSection.tsx`, inside `SettingsGateway.tsx`): how long the gateway keeps
remembering which instance a conversation ran on after its last turn. It is the gateway's fifth
limit, `gateway.affinity-ttl`, saved by the section's one Save with the four limits of brief 68 GQ.2
(user request, 2026-12-12). Criteria `75 AT.n`; `grep -rn "75 AT" fe/src` finds nothing
(2026-12-12).

Grounded in (read 2026-12-12, HEAD 77880664 plus the uncommitted work in the tree):
- `ARCHITECTURE.md` "The conversation's key (GW5)" (line ~7353): a conversation's turns go to the
  backend that holds its prompt cache; the table is held in memory only, **4096 entries, the oldest
  dropped, 1 h idle**, never logged; a sticky backend that is down or no longer lists the model gets a
  new choice, which sticks. `crates/gateway/src/affinity.rs`: `IDLE` (3600 s, fixed today),
  `MAX_ENTRIES` 4096; an entry's idle time restarts at each use.
- `PLAN.md` GW5c (line ~877): `gateway.affinity-ttl`, default 1 h, bounds 1 min to 24 h, restarting
  on each use; set from Settings > Gateway beside the four limits with the same one Save and the
  gateway's restart, and by `pai node set`. Slices: the manager's setting and bounds, the bff row,
  this page, the gateway reading it at start.
- Brief 68 section 3 (GQ5) and its code: the `gateway` row of `GET /api/settings`
  (`figuresOf`, `GatewayBindSection.tsx` 267; each figure `{value, effective}`, the row's
  `revision`), `PUT /api/settings/gateway` (`crates/bff/README.md` line 168: the value's members
  optional, `null` removing one, 422 `{key, args, field}`), the page's constants `FIGURE_BOUNDS`
  (line 311: "the row carries none"), `FIGURE_NAMES`, `FIGURE_IDS`, `FIGURE_LABEL`, `FIGURE_UNIT`,
  `FIGURE_REFUSAL`, `figState`, `figIsDirty`.
- `fe/DESIGN.md` 5.2 Field, Default box, Unit, Hint, Error, Clash line, Section save; the wording
  rule "Figures from the server are shown as sent, in the unit the API names" (line ~1340), which
  this brief amends (section 6).

## 0. Before this brief can be built (for the coordinator)

1. **The names this brief assumes from the slices before it** (not designed yet in
   `ARCHITECTURE.md`; the architect or the manager slice may rename them, and this brief follows):
   the `gateway` row's fifth member **`affinityTtl`** `{value, effective}` in whole seconds (`value`
   absent or `null` when `gateway.ini` has no line, `effective` 3600 then); the same member in
   `PUT /api/settings/gateway`'s value (a whole number of seconds, or `null` to remove the line);
   its refusal **422 `{key: "gateway-affinity-ttl-invalid", args: ["<refused value>"], field:
   "affinityTtl"}`**, `args[0]` the seconds the page sent. The bff's `field` table
   (`crates/bff/src/node.rs` ~810) gains `"gateway-affinity-ttl-invalid" => Some("affinityTtl")`.
2. **Bounds 60 to 86400 s, default 3600 s**, as the PLAN says ("recommended bounds, to confirm"): the
   page's constants follow whatever the manager slice pins, and section 7 asks the user.
3. The row carries no bounds or default (as the four today, 68 GQ.2): the page keeps them as
   constants and the manager checks again. If the manager slice adds `min`, `max`, `default` to the
   row, the page still uses its constants (one rule for the five fields); reading them from the row is
   a later slice for all five at once.

## 1. The decision: typed in minutes

The file and the API carry whole seconds. The field is typed and shown in **minutes**, unit `min`,
bounds **1 to 1440**, default **60**; the page sends `minutes x 60`.

Weighed (preference, labelled as one where it is):

| Shape | For | Against |
| --- | --- | --- |
| Seconds, as the file (`3600`, 60 to 86400) | Exact; the API's unit, no conversion; same unit as Queue wait | `3600` and `86400` are not read as "an hour" and "a day" at a glance; five digits; a slip of one zero is 10 h instead of 1 h |
| Number plus a unit select (min / h) | Reads naturally either way | Two controls and two Tab stops for one figure; a closed select fires `change` on each arrow key (playbook pitfall); dirty, clash and refusal rules for a pair; the Default box must drive both. Too much for one field |
| Hours | Short | Cannot say 30 min, the likeliest shortening |
| **Minutes (chosen)** | One input like its neighbours; every sensible value is a small whole number (15, 30, 60, 120, 240, 1440); the conversion is exact both ways for every value the page sends | A value someone wrote in seconds that is not whole minutes (`pai node set`, a hand edit) cannot be shown exactly: AT.4 handles it |

## 2. What the user sees

Settings > Gateway, Address and limits, at 1280 px (only the end of the section shown):

```
Queue wait               [x] default [   30 ] s
Body size limit          [x] default [   32 ] MiB
                         Memory for request bodies, at most: 1 GiB (32 requests of up to 32 MiB each).
Conversation stickiness  [x] default [   60 ] min
                         The gateway is running: saving restarts it, ... (only while it runs)
                         (Save and restart gateway)
```

The new field comes **last**, after the body size field and its memory line, before the restart
note. Reason: the four limits above it decide how many requests the gateway takes on and the memory
line sums two of them; this one decides where a request goes. Putting it between them would split
the pair the memory line multiplies.

At 320 px: the label stacks above the control as every Field; Default box, input (`4rem` basis, at
most `10ch`) and `min` on one line (Unit rule); no sideways scroll. At 200 % text the same, the label
wrapping on two lines at most in the stacked layout.

## 3. Criteria

- **75 AT.1, the field.** After `#gateway-settings-memory` and before the restart note (68 GQ.4), one
  Field `fieldset` like the four of 68 GQ.2: legend `settings-gateway-affinity-ttl`, its About hint
  `settings-gateway-affinity-ttl-hint`, a Default box `#gateway-settings-affinity-ttl-box`
  (`field-default`), a text input `#gateway-settings-affinity-ttl-control` `inputmode="numeric"`, and
  the literal unit `min` after it, the unit's id first in the input's `aria-describedby`
  (`fe/DESIGN.md` Units). In code it is the fifth entry of `FIGURE_NAMES` (`affinityTtl`, last),
  `FIGURE_IDS` `affinity-ttl`, `FIGURE_BOUNDS` `{min: 1, max: 1440}` (minutes), `FIGURE_LABEL`,
  `FIGURE_UNIT` `min`. ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions))
- **75 AT.2, the read.** `figuresOf` requires `affinityTtl` as it does the other four: a `gateway` row
  without it, or with `effective` not a number or `value` not a number or null, fails the page's read
  (68 GQ.1's rule). A test per shape (missing, `effective` a string).
- **75 AT.3, loaded, whole minutes.** `value` absent or `null`: the box ticked, the input disabled
  showing `effective / 60` (`60` for the default). A `value` that is a multiple of 60: the box **[Superseded: a ticked field shows its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
  unticked, the input holding `value / 60` (`7200` shows `120`).
- **75 AT.4, loaded, not whole minutes** (written in seconds by `pai node set` or a hand edit, e.g.
  `90`). The box unticked; the input holds `Math.round(value / 60)`, at least `1` (`90` shows `2`,
  `30` shows `1`); one `p.intro#gateway-settings-affinity-ttl-exact` under the field holding
  `settings-gateway-affinity-ttl-exact` with `{0}` the file's seconds, in the input's
  `aria-describedby` after the unit. The field is **clean** in that state (the loaded state is the
  shown text), so a Save of other fields does not send `affinityTtl` and the file keeps its `90`. The
  line goes as soon as the input's text or the box differs from the loaded state. Restoring the box
  alone (ticking Default and unticking it again, with no typing) brings the line back and leaves the
  field clean (GW5g). Typing into the input is an edit, even the shown number typed back (clearing
  `2` and typing `2` over `90`): the field stays dirty and the line stays away, the user having set
  that many minutes (GW5f). Same for an `effective` that is not whole minutes while ticked (not expected:
  the default is 3600), shown rounded, no line. **[Superseded: a ticked field shows its default, not the figure in use; see `fe/DESIGN.md` "Default box" and brief 133.]**
- **75 AT.5, dirty and what is sent** (68 GQ.5 extended). The field is dirty by `figIsDirty` as the
  others (the box differs, or the unticked input's number differs from the loaded text's number), and,
  over a line that is not whole minutes, once the input has been typed into (AT.4, GW5f: the shown
  number typed back sends `n * 60`, `120` for `2` over `90`; a tick and untick alone does not). The
  PUT's value holds `affinityTtl` only when it is dirty: `null` when the box is now ticked over a
  loaded line, else `Number(text) * 60` (an integer of seconds). Never a fraction, never the minutes.
  The unsaved-changes guard counts it as it counts the four.
- **75 AT.6, the page's check** (68 GQ.6's order: it is checked last, after Body size). Unticked and
  empty: `field-error-required`. Not a whole number from 1 to 1440: `field-error-number` with `1` and
  `1440`. The error under the field, `aria-invalid` and the focus on its input when it is the first
  in page order; the section's alert `save-invalid`; nothing sent.
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion))
- **75 AT.7, the refusal (422).** `field` `affinityTtl` with `gateway-affinity-ttl-invalid`: the error
  `api-gateway-affinity-ttl-invalid` under the field (`{0}` the refused seconds, as sent by the
  server), the focus on the input, nothing saved, the other fields as left (68 GQ.8). An entry in
  `FIGURE_REFUSAL`.
- **75 AT.8, changed elsewhere (409).** As 68 GQ.9 for a figure: the Clash line's value is the fresh
  `value / 60` followed by ` min` when it is a multiple of 60, else the fresh seconds followed by
  ` s` (`field-changed-elsewhere`), `field-changed-elsewhere-unset` when the fresh row has no line;
  "Use this value" (`field-use-elsewhere-for` with `settings-gateway-affinity-ttl`) takes the fresh
  state as AT.3 or AT.4 load it. An unedited field takes the fresh value silently, AT.4's line
  following it.
- **75 AT.9, saving and saved.** Nothing new: 68 GQ.7's status texts, poll pause and read-back; after
  the read-back the field shows the saved row as AT.3 loads it. The restart note (68 GQ.4) already
  tells that a save restarts a running gateway.
- **75 AT.10, the intro.** `settings-gateway-settings-intro` changes to the new text in section 5
  (it now names the fifth field's job).
- **75 AT.11, the UX check** passes with section 8's states: axe clean, no sideways scroll, three
  engines, 1280 and 320 px, light and dark; the review measures Default box, input and `min` on one
  line at 320 px and at 200 % text.

Clicks from the Overview: Settings > Gateway (1, the nav), untick default and type (2), Save (3), as
the four.

## 4. States

| State | What shows | Key |
| --- | --- | --- |
| Loading, read failed, not installed | as brief 68 section 4 (the section absent until read; absent when not installed) | as today |
| Default | box ticked, input disabled showing `60` | `field-default` |
| Set, whole minutes | box unticked, input `value / 60` | |
| Set, not whole minutes | input rounded, the exact line | `settings-gateway-affinity-ttl-exact` |
| Check failed | error under the field, alert | `field-error-required`, `field-error-number`, `save-invalid` |
| Refused 422 | error under the field | `api-gateway-affinity-ttl-invalid` |
| 409 | Clash line under the field | `field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere-for` |
| Saving, saved, restart failed, other failures | as 68 GQ.7, GQ.10 | as today |

Nothing on the page waits on anything new: the field is part of the read the page already makes.

## 5. Strings (`fe/src/strings/en_US.json`)

New:

| Key | English |
| --- | --- |
| `settings-gateway-affinity-ttl` | Conversation stickiness |
| `settings-gateway-affinity-ttl-hint` | How long, after a conversation's last turn, the gateway keeps sending its next turn to the same instance, which still holds its prompt in cache and need not read it again. A longer time keeps more conversations on their instance and holds more of them in memory (at most 4096, the oldest forgotten first). It only matters where two or more instances serve the same model.\nDefault: 60 min (1 hour). From 1 to 1440 min (24 hours). |
| `settings-gateway-affinity-ttl-exact` | The file holds {0} s, which is not a whole number of minutes; it is kept unless you change this field. |
| `api-gateway-affinity-ttl-invalid` | Enter a whole number of minutes from 1 to 1440 ({0} s was refused). |

Changed:

| Key | English |
| --- | --- |
| `settings-gateway-settings-intro` | Where the gateway listens, how many requests it takes on and how long it keeps a conversation on one instance. One Save writes them together. |

Reused unchanged: `field-default`, `field-error-required`, `field-error-number`, `save-invalid`,
`field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere-for`, and every
68 GQ status text. The unit `min` and the `s` of the clash line are literals in the code (units are
not strings, `AGENTS.md`). "4096" is a design figure (`MAX_ENTRIES`, `ARCHITECTURE.md` "The
conversation's key"), not a measured one; if the architect changes the cap, the hint changes with it.
"Instance", not "backend": the page's word for what the gateway relays to (68's in-flight hint).

Same names as `pai` (principle 1): the CLI flag and `node show` label are GQ4's and GW5c's, not built
yet for this figure. Proposed for the CLI slice: label `Conversation stickiness` in `node show`, and
the flag taking the same minutes or a suffixed duration; if it takes seconds, the web and the CLI
differ on purpose in the unit only (section 7, question 2).

## 6. Change to `fe/DESIGN.md`

The rule "Figures from the server are shown as sent, in the unit the API names (MiB), never
converted" gains one exception, for an editable duration whose bounds span minutes to hours: it is
typed and shown in minutes when the conversion is exact for every value the page sends, a loaded
value the unit cannot show exactly keeps its exact figure in a line under the field and is not sent
unless changed (this brief, AT.4). Written in `fe/DESIGN.md`.

## 7. Accessibility (WCAG 2.2 AA)

- Label, unit, bounds and default visible: legend, `min` after the input, the hint's last line
  ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)); unit and exact line in the input's
  description ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- A screen reader reads "Conversation stickiness, edit text, 60, min" and, while shown, the exact
  line (words vary by reader, not measured). No live region: the exact line follows the user's own
  change ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) asks none).
- Default box native checkbox, disabled input readable ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
- Errors in text under the field and in the alert, focus moved
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).
- Focus order (Tab): after Body size's input, this field's About, box, input, then Save
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); no sticky bar on this page, so
  [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum) holds as today.
- Reflow at 320 px, text at 200 %, text spacing
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text),
  [1.4.12](https://www.w3.org/TR/WCAG22/#text-spacing)).
- Targets as the neighbours (40 px controls, [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).

## 8. Tests and the UX check

Today's tests that change:
- `fe/src/SettingsGatewayLimits68.test.tsx`: the field order (68 GQ.2) gains the fifth field last;
  any test that lists `FIGURE_NAMES`, counts the section's fieldsets or checks the focus order after
  Body size. The PUT bodies it pins stay (an untouched fifth field is not sent).
- `fe/src/test/bff.ts` ~3328: the `gateway` row fixture gains `affinityTtl: { effective: 3600 }`.
- `fe/src/SettingsGatewayOpen68.test.tsx`, `SettingsSystemGateway36b.test.tsx`: only if they build the
  row by hand without the fixture (a row without `affinityTtl` now fails the read, AT.2).

The stub (`fe/ux/stub.py`): the `gateway` row gains `affinityTtl` `{effective: 3600}`; `gwrow=set`
gives it `7200`; new `gwrow=odd` gives `90` (the other four as `set`); `gqput=ttl` answers 422
`{key: "gateway-affinity-ttl-invalid", args: ["60000"], field: "affinityTtl"}`.

States in `fe/ux/check.js`:
- `settings-gateway-settings` gains `#gateway-settings-affinity-ttl-box:checked` and the input's
  value `60`.
- `settings-gateway-settings-set` gains the box unticked and the value `120`.
- New `settings-gateway-affinity-ttl-odd` (`gwrow=odd`): value `2`, `#gateway-settings-affinity-ttl-exact`
  holding `90 s`.
- New `settings-gateway-affinity-ttl-check`: untick, type `2000`, Save: the error, the alert, focus
  on the input.
- New `settings-gateway-affinity-ttl-refused` (`gqput=ttl`): untick, type `1000`, Save: the refusal
  under the field.

## 9. Out of scope

- The gateway reading the setting and the table's cap (GW5c's other slices; the cap's oldest-inserted
  drop, `PLAN.md`).
- A display of how many conversations the table holds now, or of hits (`affinity_total` in
  `/metrics`): a later idea, not asked.
- Reading bounds and defaults from the row for all five fields (section 0.3).
- The CLI's wording beyond the proposal in section 5.

## 10. Questions only the user can answer

1. **Bounds**: 1 minute to 24 hours, default 1 hour (the PLAN's "recommended bounds, to confirm").
   Recommended: keep them.
2. **The CLI's unit**: should `pai node set gateway --affinity-ttl` take minutes (as the page), a
   duration with a suffix (`90m`, `2h`), or seconds (as the file)? Recommended: minutes, so the two
   clients agree and AT.4's odd value arises only from a hand edit.
