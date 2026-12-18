# Brief 114: what is left of step 33 (PLAN step 33, after brief 90)

The open items of `PLAN.md` step 33 the coordinator kept (2026-12-18): 90f's unread own name, the 90.12 fold
pair, the Used by table's spacing and width, and the two switch fields (90d on the instance page, 90e on the
instance profile page). Criteria are `S114.N`; test names cite `114 S114.N`. Out of scope: every "Later" item of
step 33, the `shadow_owners` parse and the double pool read (bff, reviewer's), and the `serverNow`/`runsNow`
`useEffect` window.

Measured on the current build, Chromium, stub defaults (`build/ux-review/114/measure.js`, `ub.js`, 2026-12-18):

| What | 1280 px | 320 px |
|---|---|---|
| Instance page, Profile in use: select / button | 90 / 135 px wide, one row | same, one row |
| Hint box bottom to the Open link box top | 4 px (the rest is the lines' leading; the link's `p` sits 6 px under the hint's box) | same |
| Status line | after the `.field`, at the section's left edge (x 288), under the Open link | x 16 |
| Instance profile page `default`, Server profile in use | select 90 px, button 186 px, Open link under the hint | the button fits beside the select |
| The Open link after another server profile is chosen (`fast`) | still `#/profiles/server/default` | same |
| Used by table (model page, `shadows=two`) | 880 px wide, its widest cell's text 154 px; the cards below are 672 px (42rem) wide; the Expand all row starts right at the table's bottom (its own top margin only) | 288 px |

## Part 1. A configuration with no own name (90f) (S114.1, S114.2)

What exists (`fe/src/InstanceProfilePage.tsx`): `rowName` (1353) is `entry.name ?? nameOfModel(entry.id)`, so a
Shadow whose `name` is `''` shows an empty link, and one whose `name` is missing looks its Shadow id up in the
model names (which hold no Shadow id) and shows `name-unread`. `modelUnread` (656) checks the original only, so
neither case raises the names-failed line. The bff always sends the name and the add refuses an empty one: this
is a malformed or older reply, rare, but the page must not show a blank link.

**S114.1** A row's label: the entry's own `name` when it is a non-empty string; else, for a Shadow
(`shadowOf` present), the text `name-unread` ("Name not read", existing key); else (no `shadowOf`, an older
reply) `nameOfModel(entry.id)` as today. The label stays the link to the entry's page by its id, so the row is
still reachable ([2.4.4](https://www.w3.org/TR/WCAG22/#link-purpose-in-context): the link's text says the name
is not read, its row's other cells say which model). No row shows an empty link.

**S114.2** That row counts as unread: `modelUnread(m)` is also true for a Shadow whose own name is `''` or
missing. The page's names-failed line and Read again then show, as for any unread name (28 V2b.2), and Read
again reads the page's document again with the names. Pins: two new tests (name `''`, name missing) in a new
`InstanceProfileUnreadName114.test.tsx`, each asserting the row link's text is `name-unread`, its `href`, and the
page's names-failed line.

## Part 2. The configurations table's fold with no sub-pixel band (S114.3)

What exists (`fe/src/index.css` ~1286 to 1312): `.placement-inline, .model-inline` are hidden in a
`(min-width: 640px)` block and shown in a `(max-width: 639.98px)` block. At a width between the two (639.99 px,
reachable with zoom or a fractional device pixel ratio) neither block applies: the columns show (base) and the
lines show too (their base has no `display: none`). Brief 93 fixed its own pair by hiding the line in the base
rule (`.used-by-inline`, ~1230).

**S114.3** As 93 does: `display: none` goes into the base rule of `.placement-inline, .model-inline` (the one
that sets their colour, or a new base rule placed before the narrow block), and the `(min-width: 640px)` block
that hides them is removed; the `(max-width: 639.98px)` block keeps showing the lines and hiding the columns.
At every width exactly one of the two shows. Pins that flip: `fe/src/InstanceProfileTable90bCss.test.ts` reads
the hide rule in `MIN_640` (lines ~108 and ~157): it becomes "the base rule hides `.model-inline` and
`.placement-inline`, and no `(min-width: 640px)` block names them", as `ModelProfileUsedBy93Css.test.ts` pins
for 93. No UX state changes (the band is below one pixel; the existing fold states at 320 and 1280 keep passing).

## Part 3. The Used by table: room under it and a narrower box (S114.4)

**S114.4** On the model page, `table.used-by`:
- has `margin-bottom: var(--space-5)` (24 px), so the Expand all row no longer hugs it: the space from the
  table's bottom to the Expand all row's top is 24 px plus that row's own top margin, measured, never less
  than 24 px;
- is at most `42rem` wide (`max-width: 42rem`, 672 px), the width of the cards below it, so at 1280 px its
  right edge lines up with the cards' (within 1 px) instead of running 208 px past them; it keeps
  `width: 100%` under that, so at 320 px it is the column's 288 px as today and the fold (93) is unchanged.
  Preference: one shared right edge with the cards, rather than `width: auto`, which would leave a table of
  ~330 px whose width changes with the names.
- `fe/src/HearthTokens.test.ts` H1a.12 freezes min sizes only: `max-width` needs no amendment there.

Pins: `fe/src/ModelProfileUsedBy93Css.test.ts` gains the two declarations. UX check: the probe
`model-profile-used-by-narrow` (check.js ~9439) gains at 1280 px "the table's right edge is the first card's
right edge within 1 px" and "24 px or more under the table to the next element", at 320 px "the table is the
column's width"; states `model-profile-used-by-fold` and `used-by-disabled` run it.

## Part 4. The two switch fields, one shape (90d and 90e) (S114.5 to S114.9)

The instance page's "Profile in use" (`fe/src/InstanceProfileSection.tsx` 294 to 371) and the instance profile
page's "Server profile in use" (`fe/src/InstanceProfilePage.tsx` ~1095 to 1180) are the same field. Today each
shows the row [select][Switch], then the hint, then the Open link on a line of its own, and the status line after
the field at the section's edge, far from the button that caused it. The plan asked for a smaller gap from the
hint to the link: measured, the boxes are already 4 px apart, so the space a user sees is the two lines'
leading and cannot shrink much. The better fix removes the gap: the link joins the row. Same design on both
pages, so a user learns it once.

**S114.5** The row, on both pages: `[select][Switch …][Open this …]` in the one `.field-control` row, the link
last, centred on the row's line (its centre within 1 px of the button's), a 24 px box at least
([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)). The select has `min-width: 12rem` and keeps
`max-width: 100%`, so a short name no longer makes a 90 px box and a long one never overflows. Under 45em, or
whenever the row is too narrow, it wraps as a flex row does: the select first, then the button, then the link
(at 320 px: the select's 192 px box on its line, the button and the link after it). The hint follows the row,
unchanged. The link's `p` under the hint is gone. The cases where no link is drawn today (no profile, a pool
that lacks it, the pool failed) still draw none.

**S114.6** While the select shows a choice other than the profile in use, the Open link leads to the **shown**
choice (`instanceProfileHref(shownChoice)`, `serverProfileHref(shownChoice)`), on both pages: "Open this server
profile" sits beside a select showing that profile, and "this" is read as the one shown. With nothing chosen it
leads to the one in use, as today; with the choose option shown there is no link, as today. The link's text does
not change. (This is 90e's ruling, applied to the instance page too for one rule; drop the instance page half if
the coordinator wants 90e only.)

**S114.7** When the field is drawn, the section's status line (`role="status"`), the alert, and the Sign in
button the alert asks for move **into the `.field`**, after the hint (and after the `FieldError` on the server
page), in that order: from 45em they sit in the control column, under the hint (`.field > :not(.field-label)`
already places them there), beside the control that caused them (DESIGN.md principle: status beside its
control). The status keeps no height while empty. When the field is not drawn (case (d), the pool failed or
nothing to switch to), they stay where they are today. `NamesFailed`, the not-converged rows and the restart
offer stay after the field (they are about the section, not the switch).

**S114.8** Keyboard and screen reader: Tab order select, button, link, then Sign in when it shows, as today
([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); the select's description is still the hint (and the error
on the server page). A switch's status is announced as today (the `role="status"` element is the same one,
moved, mounted empty: [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The focus after a 2xx stays on
the button (90.5). No sideways scroll at 320 px and at 200 % text
([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

**S114.9** Pins that flip, rewritten, not deleted:
- `fe/src/InstanceProfileSwitch90a.test.tsx` 244 ("label, select, button, hint, then the open link") becomes
  "label, select, button, open link in the control row, then the hint, then the status"; 269 and the (a), (c),
  2a cases keep the link's text and `href`; add S114.6 (choose `coder`: the link leads to `coder`'s page; put
  back: to the one in use).
- `fe/src/InstanceProfileServerSwitch90c.test.tsx` 330 ("the Open link after the hint") the same; 285 (the pool of
  one has the pool of three's elements) keeps its comparison; add S114.6 (choose `fast`) and S114.7 (after a
  refusal with no field, the alert is a child of the `.field`, after the hint and the error).
- `InstanceProfileSection35.test.tsx`, `InstancePage.test.tsx`, `NamesPagesV2b2.test.tsx`,
  `NotConverged30Instance.test.tsx`, `InstanceProfiles2.test.tsx`, `InstanceProfiles5.test.tsx`: any that finds the
  status or the alert as a child of the section, or the link in a `p`, reads them in their new place.
- UX check: the probes `instanceProfileSwitch` (check.js ~7644) and `serverSectionProbe` (behind
  `instance-profile-server-open`, `-none`, `-switch-done`, ~7619 to 7641) gain: the link inside `.field-control`,
  its centre on the button's within 1 px at 1280 px, the select's width at least 192 px (12rem at 100 % text), at
  320 px no sideways scroll; after the `-switch-done` chains, the status text's box is inside the `.field` and its
  left edge is the select's. New state `instance-profile-server-chosen` (`#/profiles/instance/default`, a `script`
  step setting the select to `fast` with the prototype setter and a bubbling `change`, no press): the Open link's
  `href` is `#/profiles/server/fast`.

## Strings

None new, none changed: `instance-profile-open`, `instance-profile-server-open`, `name-unread`, the switch keys
keep their words.

## Files the coder touches

`fe/src/InstanceProfilePage.tsx` (1, 4), `fe/src/InstanceProfileSection.tsx` (4), `fe/src/index.css` (2: the
fold; 3: `table.used-by`; 4: the select's `min-width: 12rem` in these two fields, and the link's box in the row).
The tester: the tests named above, `fe/ux/check.js` (the probes and the new state). No stub change: the stub
records the server switch already (90c) and `shadows=two` gives the Used by rows.
