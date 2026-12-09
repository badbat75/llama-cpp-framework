# Brief 54: the clash line's room above and below, Start from padded at the top only, and the port refusals on the switch

Criteria are numbered **54.n**; test names cite them so (`54.3`). No `54.` id exists in `fe/src`
(grep, 2026-12-09). One small slice, 7 criteria, CSS only, no text, no bff or manager change.
`PLAN.md` 13e "a later polish": brief 35's review (the switch's port refusals) and brief 53's design
advice 1 and 2.

## 0. What exists (main at 03ae3643, `fe/dist` of e3625392, measured in Chromium, Firefox and WebKit at 1280 and 320 px, `build/ux-review/54/m54.js`, `s54.js`)

- **The clash line** `p.field-elsewhere` (`fe/src/Field.tsx` `ElsewhereLine`, 124 to 156) has the
  sheet's `p { margin: 0 0 var(--space-3) }` (`fe/src/index.css` 332) and nothing of its own
  (`.field-elsewhere`, 1944, sets the colour only). Measured, the same in the three engines and both
  widths:

  | Where (UX state) | Parent | Box above | Above the line | Line to Use this value |
  | --- | --- | --- | --- | --- |
  | Chat kwargs, a generic field (`model-profile-rebased`) | `.field` grid, row gap 4 | the control | 4 | 16 (12 + 4) |
  | Model file picker (`model-profile-rebased`) | the after-block, a plain `div` (a grid item of the `.field`) | Browse | 4 | 12 |
  | GPUs (`instance-profile-entry-rebased`) | `fieldset.field` grid | the as-of read line, a `p` | 16 (its 12 + 4) | 16 |

  Two more places use the line with no UX state: the Tensor rules (`TensorPlacement.tsx` 402, in the
  `.field` fieldset after the list's `div`, as the generic field) and the optional picker's inline line
  (`OptionalPicker.tsx` 366, `p.after-radios` inside the radio row's `.field-control`, a wrapping flex
  row with a `--space-2` row gap; `.source-picker .after-radios` gives it `margin-top: var(--space-2)`).
- **Brief 53's advice as written, `.field-elsewhere { margin: 0 }`, is not enough**: measured, it
  leaves 4 px above and below in a field grid and 0 px down to the button in the file picker's
  after-block. The fix needs one rule per context (decision 1).
- **Start from** (`.radio-list`, `fe/src/index.css` 2025, from 45em): `padding-block` of
  `calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)` (6.825 px at 100 %) at both ends. The top
  half centres the legend on the first radio (53.6); the bottom half only adds room: 18.8 px from the
  last radio to the fieldset's bottom, 30.8 px to the next field's label ("Model file"), against 24 px at
  320 px, where the padding is off.
- **The port refusals on the switch** (`InstanceProfileSection.tsx` 42 to 45): `bff-port-in-use` and
  `gateway-port-in-use` show "The web UI listens on this port (...)" in the section's alert, where no
  port is in sight. The bff answers both with no args (`crates/bff/src/instances.rs` 488 to 493; the
  manager's `AddressInUse` carries the holder's name only). But **the manager's switch never refuses an
  address**: `Manager::set_instance_profile` (`crates/manager/src/manager/service.rs` 3490 to 3527)
  checks the instance, the profile and the revision, and writes; it calls neither `check_binding` nor
  `component_port_taken`, whose callers are the address write (3600, 3601), the create (3948, 3955)
  and the server profile save (5821). Since IP3c the port is the record's, set by the create or the
  address write, both of which already refuse a component's port. The two branches on the switch are
  reached only by the bff's fake manager (`crates/bff/tests/ip4_instance_routes.rs` 1745).

## Design choices (and why)

1. **8 px of room on both sides of the clash line, after a control.** The line belongs to the control
   above it and to the button below it: 8 px (`--space-2`) both ways reads as one group, as Browse sits
   8 px under its combobox (brief 53 decision 2) ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships):
   the visual grouping matches the structure; the size is a **preference**). Each context gets the
   margin that, added to its own gap, makes 8:
   - in a `.field` grid (row gap 4): `margin-block: var(--space-1)`;
   - in a plain block (the file picker's after-block, no gap): `margin-bottom: var(--space-2)`, the top
     still `--space-1` since the after-block itself sits in the field's grid (4 + 4);
   - in a radio row's `.field-control` (row gap 8): no bottom margin, and the line takes the whole row
     (`flex-basis: 100%`) so its button always starts the next row; the top keeps `.after-radios`'
     8 px, like every other line after the radios.
   This mirrors the button's own rules (`.field-elsewhere-use`, 1956 to 1964: `--space-1` in a field
   grid, `--space-2` elsewhere).
2. **After a text line, the paragraph rhythm stays.** On the GPUs field the line follows a read line
   (detecting, as of, blocks), a paragraph with its own 12 px: the line keeps 16 px under it (no top
   margin), the gap between any two paragraphs of a field. Giving it 8 there would need the read line's
   own margin taken away, which moves the read lines in every state of the card.
3. **Start from padded at the top only.** The top half is what lines the legend up with the first
   radio; the bottom half is dead space that makes the form's first field look detached from the next
   (30.8 px instead of the 24 px every other field pair has). With `padding-block: <half> 0`, measured:
   24 px from the last radio to the next label at 1280, 1024 and 720 px, the same as 320 px, and the
   legend still centred on the first radio (0.0 px).
4. **No change to the port refusals; the switch cannot raise them.** Naming a port would need the bff
   to read the instance's `Port` from the record (it reads the pool, not the record, on that route) for
   a refusal the manager never sends there. That is speculative work (AGENTS.md "Keep it simple"). The
   address save, where the refusal can happen, shows it on the Port field the user just typed, so
   "this port" points at a visible value. The fe's two branches stay as the contract lists them. What
   is wrong is the documentation: `crates/bff/README.md` 142 and 1560 and `fe/briefs/api-contract.md`
   1081 list `address-in-use`, `bff-port-in-use` and `gateway-port-in-use` on `PUT .../profile`
   (question 1 below).

## 54. Criteria

54.1 **Above the line, after a control.** Where the box right above `p.field-elsewhere` is a control
     or a control's row (the generic field's `.field-control`, the file picker's `.field-control` with
     Browse, the Tensor rules' list `div`), the line's top is 8 px (within 1 px) below that box's
     bottom. UX check: `model-profile-rebased` (Chat kwargs, Model file), 1280 and 320 px.

54.2 **Line to its button.** In every context, Use this value's top is 8 px (within 1 px) below the
     line's bottom: a `.field` grid, the file picker's after-block, the GPUs fieldset, the radio row.
     UX check: `model-profile-rebased` and `instance-profile-entry-rebased`, 1280 and 320 px.

54.3 **After a read line, unchanged.** On the GPUs field the line's top stays 16 px (within 1 px)
     below the read line above it (`instance-profile-entry-rebased`).

54.4 **The rules.** In `fe/src/index.css`, by the clash line's rules (1942 to 1964), the line's
     margins are set by `.field-elsewhere { margin: var(--space-1) 0 }`,
     `:not(.field) > .field-elsewhere { margin-bottom: var(--space-2) }` and
     `.field > p + .field-elsewhere { margin-top: 0 }` (measured, decision 1: 8, 8 and 16 px in the
     three engines), and in the radio row
     `.field-control > .field-elsewhere { flex-basis: 100%; margin-bottom: 0 }` placed so that it wins
     over the `:not(.field)` rule (same specificity, later in the sheet), the top still
     `.source-picker .after-radios`' `--space-2`. The coder may write them otherwise if the geometry of
     54.1 to 54.3 holds; jsdom cannot see margins, so the UX check is the test.

54.5 **Nothing else of the clash moves.** 53.2 holds unchanged (8 px from Use this value to the next
     visible box; no margin-bottom on a button that is its field's last box); the line keeps
     `--fs-body`, `--muted` and its value's `overflow-wrap: anywhere` (53.1); no state scrolls
     sideways at 320 px; axe finds nothing new.

54.6 **Start from, top padding only.** From 45em `.radio-list` has
     `padding-block: calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2) 0` (top only). On the
     New model profile form (`model-profiles-new`), at 1280 px: the last Start from label's bottom to
     the next field's label top is 24 px (within 1 px), the same as at 320 px; 53.5 and 53.6 hold
     (labels 8 px apart, one left x, at least 24 px high; the legend's centre on the first label's
     within 1 px). With the pool empty (two choices) the same holds (designer's review, not the check).

54.7 **The port refusals keep their text.** `api-bff-port-in-use` and `api-gateway-port-in-use` and
     their use on the address save and the switch are unchanged (35 P.3, P.4, P.6a, P.6b stay green).

## 1. Texts

None change, none are added.

## 2. Keyboard and screen reader

Nothing changes: the same elements in the same order, the same names and descriptions. Only room moves.
Text at 200 % and 320 px: the margins are tokens in `rem`, so they scale with the text; no sideways
scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

## 3. The UX check (`fe/ux/check.js`)

No new state.

- `clashGeometry` (4082): for each `p.field-elsewhere`, add the line-to-button gap (8 within 1, 54.2)
  and the gap from the previous visible box, walking up to the parent's previous sibling when the line
  is its parent's first visible child (the file picker's after-block): 8 within 1 when that box is not
  a `p` (54.1), 16 within 1 when it is (54.3). Element boxes only, never `Range` rects.
- `startFromStack` (after 4160): at 1280 px, the last label's bottom to the top of the first `label`,
  `legend` or `.field-label` of the next visible sibling of the Start from fieldset: 24 within 1 (54.6).

## 4. Tests that change

- None in jsdom: no class, no element and no text changes. `fe/src/HearthTokens.test.ts` H1a.12
  freezes min-heights and min-widths only; no size is added.
- The UX check gains the probes of section 3; the tester writes them, red against today's sheet
  (measured: 4 and 16 px, 30.8 px).

## Out of scope

- Naming the port in `bff-port-in-use` and `gateway-port-in-use` (decision 4).
- The read lines' own spacing on the GPUs card (decision 2).
- The source picker's radio rows (`.source-picker > fieldset.field:not(.hf-quants) > .field-control`,
  DL1.5): they keep both paddings, since lines follow them inside the same box (38 F.11, 40 F.8).
- Whether the switch should check addresses at all (question 2 below): a manager change.
