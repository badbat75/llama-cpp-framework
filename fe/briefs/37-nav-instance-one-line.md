# Brief 37: an instance's name in the nav stays on one line

Criteria are numbered **37 NW.n**; test names cite them so (`37 NW.2`). One small slice, 6 criteria.

## 0. The bug and where it is

User, 2026-12-04: an unlabelled instance reads "llama.cpp :8580" (`instance-name-auto`, `{0} :{1}`,
`fe/src/Instances.tsx` 93 `instanceName`), and in the nav pill that selects it ":8580" wraps to a
second line.

- Where: the nav's instance links, `fe/src/App.tsx` 749 to 766 (`a > svg.icon + span.nav-instance`),
  styled by `.nav a` (`fe/src/index.css` 571: `padding: var(--space-1) var(--space-4)`),
  `.nav a:has(> .icon)` (588: `flex-wrap: wrap`) and `.nav-instance` (596: `flex: 1 1 4rem;
  min-width: 0; overflow-wrap: anywhere`), in the 248 px column (873). The Overview tile (`.tile-id`)
  and the instance page's `h1` do not wrap the same name at 100 % text (measured below): out of scope.
- Why: the instance pills sit two indents deep (left edge at x 60, right at 248: 188 px), and the
  pill's 16 px paddings, the 21 px icon and the 8 px gap leave the text 126.8 px. The current entry is
  bold (`.nav a[aria-current='page']`, weight 600, index.css 611), which widens the name:

  | Name | Regular (px) | Bold (px) |
  |---|---|---|
  | `llama.cpp :8580` | 122.4 | 130.6 |
  | `llama.cpp :65535` (widest port) | 130 | 139.3 |
  | `Unnamed instance` | 139.9 | 147.4 |

  So the name fits while not selected and wraps at the space the moment it is selected: the pill
  grows from 34 to 61 px and the entries below jump down. "Unnamed instance" wraps even unselected,
  and the 64-character label of `list=many` takes 6 lines (166 px).
- Reproduced with the UX stub (`list=many`, `#/instances/coder`) in Chromium, Firefox and WebKit, light
  and dark: wraps at 1280 px (2 lines, 61 px) in all three, does not at 320 px (the open menu is
  wider, 183 px of text). Screenshots and scripts: `build/ux-review/pw1/` (`1280-light-coder-current.png`,
  `1280-dark-coder-current.png`, `320-light-coder-current.png`; `pw1b.js` measures).

## 1. Decision

The instance's name is one line in its pill: the pill gives the name room, and only a name longer
than the line (a long user label) ends with an ellipsis, its full text kept in the link's name, in a
`title`, and on the page the link opens.

1. **Room.** The instance link's horizontal padding goes from `--space-4` to `--space-2` (16 to 8 px a
   side), which gives the text 142.8 px: `llama.cpp :65535` in bold (139.3) fits with 3.5 px to spare,
   in the three engines. The column stays 248 px. Measured by injection, both options:
   - widening the column to 272 px also fits, but at 960 px and 200 % text it scrolls the page
     sideways by 17 px (a `label.check` of the instance page ends at x 977): rejected;
   - the narrower padding keeps the 248 px column and every other entry where it is; the instance icons
     move 8 px left (x 68), still inside their group's indent. Chosen.
2. **One line.** `.nav-instance` does not wrap: `white-space: nowrap`, `overflow: hidden`,
   `text-overflow: ellipsis`, as the chips do (DESIGN.md 5.2, user 2026-11-21: "one line with an
   ellipsis"). Its `overflow-wrap: anywhere` goes: it existed for a 40-character id with no break point
   (20 N.11), and the entry no longer shows an id (16 17f.2: label, engine and port, or "Unnamed
   instance").
3. **The full name stays reachable.** The span carries `title` = the name (mouse hover). The link's
   accessible name is its text, which the ellipsis does not cut (2.4.4), and the link opens the
   instance page whose `h1` is the whole name: W3C's Understanding 1.4.12 accepts an ellipsis when the
   truncated text is available "on a linked page". No `title` on the `a` itself, so the name is not
   read twice as a description.
4. **No non-breaking space in the string.** `instance-name-auto` stays `{0} :{1}` with a plain space.
   Tried by injection: with U+00A0 the instance page's `h1` at 320 px and 200 % text still takes 2 lines
   but breaks inside the port (`h1` keeps `overflow-wrap: anywhere`), worse than at the space. The nav
   no longer wraps anywhere, so it needs no U+00A0.

Trade-off, said on purpose: at 200 % text in the 248 px column the names already sat under their icon
(the `.nav a:has(> .icon)` wrap, unchanged) and were whole across several lines; now they are one line
cut with an ellipsis ("Coding a..."), whole on the page each link opens (1.4.12 as above).

## 2. Texts

No key changes. `en_US.json` is untouched.

## 3. Criteria

**37 NW.1 The run's rule.** `index.css` keeps one top-level rule `.nav-instance`, declaring exactly
`flex: 1 1 4rem`, `min-width: 0`, `white-space: nowrap`, `overflow: hidden` and
`text-overflow: ellipsis`, no custom property. This amends the test of 20 N.11 in
`fe/src/NodesMenu2.test.tsx` 551 (three properties, `overflow-wrap: anywhere`) and the sheet-wide
`overflow-wrap` list of `fe/src/Reflow.test.ts`, which loses `'.nav-instance = anywhere'` (line 233);
`'.nav a = anywhere'` and `'.nav a:has(> .icon) = break-word'` stay.

**37 NW.2 The room.** `index.css` gains one top-level rule `.nav ul[aria-labelledby='nav-host'] a`
declaring only `padding-inline: var(--space-2)`: the instance links alone, picked by the list
the host labels (the selector form `.nav ul[aria-labelledby]` already uses), never by
`.nav-instance`, which the host link's span carries too (amended after the review, 2026-12-04: a
`.nav a:has(> .nav-instance)` rule also narrowed `#nav-host`). `.nav a` keeps
`padding: var(--space-1) var(--space-4)`; the `.layout` column stays `248px` (the ux check's
`nav-column` probe unchanged). The host link (`#nav-host`) and the Overview, Profiles and About links
keep the 16 px padding: the test reads the rule's selector and declaration from the sheet, and no
rule whose selector matches `#nav-host` (`:has(> .nav-instance)` among them) sets a padding.

**37 NW.3 The title.** Each `span.nav-instance` has `title` equal to its text, which is
`instanceName(i)`: the label (`Coding assistant`), the engine and port (`llama.cpp :8580`), or
`instance-unnamed`. The `a` has no `title` and no `aria-describedby`; its accessible name is the name
alone (`getByRole('link', { name: 'llama.cpp :8580' })`), unchanged from 16 17f.2.

**37 NW.3b The host's name, the same rule.** The host link keeps its `span.nav-instance` (34 NL.1),
so its name is one line with an ellipsis too, decided on purpose: a host name is one word with no
space (up to 64 characters on Linux, `gethostname`), which `overflow-wrap: anywhere` used to split
at any letter over several lines; one line keeps the host's pill 34 px like its instances, and the
node page's `h1` shows the whole name (1.4.12, as section 1 item 3). Its span carries `title` equal to
its text: the host name, else `nav-this-node` (`This node`); the `a#nav-host` has no `title` and its
accessible name stays the name alone (34 NL.1). This is an attribute on the existing span, not a
change of the nav's structure (NW.6).

**37 NW.4 The string.** `instance-name-auto` stays `"{0} :{1}"` (U+0020 between the engine and the
colon), and `instanceName` returns the label, else that text, else `instance-unnamed`, as today.

**37 NW.5 The UX check (Playwright, `fe/ux/check.js`).** A new state `nav-current-unlabelled`:
`set: 'session=admin&list=many'`, `hash: '#/instances/coder'`, `menu: true`, with a probe that, at
every width, reads the open nav and fails unless:
- the current link (`a[aria-current="page"]`) is `coder`'s, its `.nav-instance` reads
  `llama.cpp :8580`, whole (`scrollWidth <= clientWidth`) and beside its icon (its top above the icon's
  bottom);
- every instance pill is one line: its height within 1 px of 34 px, the one-line pill at 100 % text
  (a fixed figure, not `#nav-host`'s height, which this slice's rule also governs: NW.3b);
- the host link is 34 px within 1 px, its computed `padding-left` and `padding-right` 16 px, and
  every instance link's 8 px;
- the `.nav-instance` of the 64-character label (`LONG_LABEL`) is cut (`scrollWidth > clientWidth`),
  and the other three are whole.
The probe measures at 100 % text only and says nothing in the 200 % text pass, where every name is
cut by design (section 1, trade-off). The existing `nav-open` expectations (check.js 296 to 330, `text: 'llama.cpp :8580'` among them) stay.
The state runs in the three engines at 1280 and 320 px, light and dark, with axe and the sideways
scroll check, as every state.

**37 NW.5b The comments.** No comment in `index.css` says the nav's names keep or need
`overflow-wrap: anywhere` any more: the comment above `.nav a:has(> .icon)` (it says the run "keeps
`anywhere` (`.nav-instance` below)") and the one above `.nav-instance` (it says "`anywhere` so a long id
breaks") are rewritten to say the run is one line with an ellipsis and a `title` (brief 37). Not
tested; the reviewer checks it.

**37 NW.6 Nothing else moves.** No change to `App.tsx`'s nav structure (20 N.3, 34 NL), to the Overview
tiles, the instance page heading or any strings file. The ux check passes with no new axe finding and
no sideways scroll at 1280 and 320 px.

## 4. Accessibility

- [1.4.12 Text Spacing](https://www.w3.org/TR/WCAG22/#text-spacing) and
  [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text): a cut name is whole on the linked
  page (Understanding 1.4.12: "if there is no mechanism to show the truncated text, it fails";
  https://www.w3.org/WAI/WCAG22/Understanding/text-spacing.html).
- [2.4.4 Link Purpose (In Context)](https://www.w3.org/TR/WCAG22/#link-purpose-in-context): the link's
  name is the full name, never the cut one.
- [1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow): no sideways scroll at 320 px (NW.6).
- [2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum): the pill stays at
  least 32 px high and much wider than 24 px with the 8 px padding.
- Focus order and keyboard use are unchanged; the 3 px focus ring with its 2 px offset still ends at
  x 253, into `main`'s padding (DESIGN.md 4).

## 5. Out of scope

- The Overview tile name (`.tile-id`) and the instance page `h1`: one line at 100 % text for every
  unlabelled name at 1280, 960 and 320 px in the three engines (measured, `pw1g.js`, `pw1f.js`); at
  320 px and 200 % text they take 2 lines, which is reflow, not this bug.
- The nav column's width and the 200 % layout of the nav (the label under its icon), unchanged.
