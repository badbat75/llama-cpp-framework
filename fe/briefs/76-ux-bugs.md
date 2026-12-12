# Brief 76: three UX bugs from the NP check run (UB)

The UX check of 2026-12-12 (NP design review, `PLAN.md` "UX bugs found by the NP design review's
check run") found three defects outside the slice it reviewed. This brief diagnoses each with a
measurement and states its fix as criteria `76 UB.n`; `grep -rn "UB\.[0-9]\|76 UB" fe/src fe/ux`
finds nothing (2026-12-12). No new string, no new component, no new token: each fix reuses what
the sheet or the code already has.

Measured on `npm --prefix fe run build` of the tree at 18:14 on 2026-12-12 (HEAD 412b6c86 plus the
uncommitted work), with the UX check's stub (`fe/ux/stub.py`) and its defaults, one browser at a
time. The probes are in `build/ux-review/ub76/`: `sp.js` (server profile, 320 px, 200 % and
200 % + 1.4.12, lists every box past the viewport; `wbr` or a CSS string as fourth argument injects
a candidate fix), `gw.js` (the client URL row's boxes at 1280 and 320 px; a CSS string as fifth
argument), `tz.js` (axe `target-size` on the model profile page at 320 px; `SWEEP=1 Y0= Y1= STEP=`
scans scroll positions).

## 1. The server profile page scrolls sideways at 320 px with 200 % text

**Measured.** `#/profiles/server/default`, 320 px: `scrollWidth` 443 (200 %) and 533
(200 % + 1.4.12) in Chromium, 444 and 533 in Firefox and WebKit, as the check said. The only boxes
past the viewport are the Bootstrap interface field's list (`ul.check-list.devices-rows`, brief 72)
and its rows: the deepest one is the `eno1` row's address line, `p.muted#…-NcclSocketIfname-line-1`,
"192.168.50.210, fd12:3456:789a:1::abcd", 338 px wide at 200 % (428 px with 1.4.12) where the
column has about 230. The IPv6 address `fd12:3456:789a:1::abcd` has no break opportunity, the
`p` is a flex item of the wrapping `li` (`index.css` 2821 to 2826, `min-width: auto`), so its
min-content (the longest word) widens the `li`, the list and the field.

**At fault.** `fe/src/ServerForm.tsx` 1420 to 1422 renders `{row.line}` as plain text. The Bind
choice's rows carry the same kind of line and render it through `BindLine`
(`fe/src/BindChoice.tsx` 277 to 294, used at 437), which puts a `<wbr>` after each `.`, `:` and `]`;
the `index.css` comment at 2875 to 2880 already says the line "breaks at its `.`, `:` and `]`
(BindLine's wbr)", which holds for the Bind choice only.

**Decision.** Reuse `BindLine`, not a CSS `overflow-wrap: anywhere` on the line. Both clear the
overflow (measured, three browsers), but `anywhere` cuts an address between any two digits
("fd12:34" + "56:…"), while `BindLine` breaks at the address's own separators, so the two lists
that show interfaces read the same (fe/DESIGN.md 5.2 Bind choice, amended).

- **76 UB.1** The Bootstrap interface row's address line (`ServerForm.tsx`, the `p.muted` whose id
  is `${fid}-NcclSocketIfname-line-${index}`) renders its text through `BindLine`, which
  `BindChoice.tsx` exports (unchanged otherwise). Test (jsdom): with an interface row whose line is
  `192.168.50.210, fd12:3456:789a:1::abcd`, the line's `p` holds a `wbr` element after every `.`
  and `:` of the text (8 here: 3 dots and 5 colons), its `textContent` is unchanged, and the radio's `aria-describedby` still names the
  line's id.
- **76 UB.2** Probe (the UX check's text pass, no change to the check): the 14 `server-profile*`
  states at 320 px, 200 % and 200 % + 1.4.12, report no `overflow:` line in Chromium, Firefox and
  WebKit (`document.documentElement.scrollWidth` equals 320). Measured with the `<wbr>` injected:
  320 in all six runs (`sp.js … wbr`).

Nothing else on the page passed the viewport at either text mode, so no other change is asked.

## 2. Settings > Gateway's client URL row is off its centre

**Measured.** `settings-gateway-client-url-long` (`settings=gwv6long`, URL
`http://[2001:db8:1234:5678:9abc:def0:1234:5678]:23600/v1`), 1280 px, Chromium: the URL span is
564 px wide in a 616 px `dd` (the 40 px button and the 12 px gap take the rest), the URL needs
about 571, so it wraps onto a second line by a few characters ("…:236" + "00/v1"). The
`.field-control` row centres its items (`align-items: center`, `index.css` 1917), so the 40 px
button sits at the middle of the two-line span (52.7 px), and the URL's first line sits 13.2 px
above the button's centre; the label (`dt`), lowered by `calc((2.5rem - 1lh) / 2)` = 6.8 px
(`index.css` 2481 to 2483) for a one-line value, sits 6.3 px above. Firefox: -13.2 and -6.4. With
the short URL (`settings=ok`) all three centres agree (0.0), so the defect is the wrapped value
only. At 320 px the same centring puts the button at the middle of a three-line URL.

**Decision.** The button belongs to the value's first line, as a radio belongs to the first line
of its label (fe/DESIGN.md 5.2 Radio group): the row aligns to the top and the URL takes the same
half-difference padding the label already has. Not chosen: shrinking the URL so it fits at 1280
(any longer host still wraps), or moving the button under the URL (a second row for one icon).

- **76 UB.3** The sheet declares, for the Value list's control row only:
  `.assets .field-control { align-items: flex-start; }` (beside the existing `flex-wrap: nowrap`
  at `index.css` 2403 to 2405) and `.assets .field-control > .mono { padding-top: calc((2.5rem -
  1lh) / 2); }` (`2.5rem` is the Copy button's own height, `.ot-add`, which grows to 80 px at
  200 % text; `var(--control-h)` is a fixed 40 px and would leave the URL and the label 13.6 px above
  the button's centre at 200 % text, measured in the final review of 2026-12-12; the label's rule at
  `index.css` 2495 takes `2.5rem` for the same reason). Padding, not a size, so `HearthTokens.test.ts` H1a.12's frozen size list is
  unchanged. Test: the sheet text (as the other sheet tests read it) holds both declarations under
  those selectors.
- **76 UB.4** Probe (the check's existing `gateway-client-url-row`, `fe/ux/check.js` 6085, no
  change): at 1280 px, in both `settings-gateway-client-url-*` states, the URL's first line and
  the label's first line each sit within 1 px of the button's centre. Measured with UB.3 injected:
  0.0 and 0.0 in Chromium, Firefox and WebKit, long and short URL. At 320 px the button's top meets
  the row's top (0.0) and the URL's first line shares its centre (0.0); the label sits above the
  value there (stacked layout), as before; no sideways scroll (320).
- **76 UB.5** Nothing else moves: the short URL's row stays 40 px high at 1280 px (measured 40.0
  with UB.3), and the copy status line keeps its margins (`index.css` 2411 to 2418).

## 3. axe `target-size` on the model profile page at 320 px

**Measured.** `model-profile-open` at 320 x 900, Chromium: after the state's clicks Playwright has
scrolled to `scrollY` 780, and the source picker's Browse button ("Browse files for Model file",
117 x 40 px, `.source-picker:nth-child(2) … .secondary`) shows 21.2 px of its height above the
sticky Save bar (`.save-bar`, top 779, 121 px high); axe reports "partially obscured (smallest
space 117.3 by 21.2 px)", the obscuring nodes being the bar's Discard and Save, and, as a
consequence, a 16.2 px neighbour offset. A scan of the same page from `scrollY` 0 to 2400 in 6 px
steps (`SWEEP=1 Y0=0 Y1=2400 STEP=6 node tz.js`) fails at 8 of 400 positions, each a different
control (the tags `+` at 252, a hint button at 594, the model file box at 732, this Browse at 780,
the projector's and the drafter's Browse at 1086 and 1392, Pooling's hint at 1956), each with its
own box 24 px or more (32 x 32, 56 x 24, 238 x 40, 117 x 40), and each obscured by the Save bar's
buttons alone. So the four states fail by where the scroll stops, not by any control's size: the
other states and the other scroll positions pass.

**Decision (the designer's, labelled as such).** This is not a defect of the page. The controls
meet 24 px; a control slides partly under a sticky bar for some positions of any scroll, and the
user brings it whole with one scroll, which the bar's `scroll-padding-bottom` also does for a
focused control (2.4.11, fe/DESIGN.md Save bar). The WCAG 2.2 Understanding page for 2.5.8 does not
treat sticky content (it exempts only targets obscured by content shown by a user interaction,
https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum.html), and axe-core measures "the
largest unobscured area" (https://dequeuniversity.com/rules/axe/4.10/target-size), so it sees
whatever the scroll leaves. Shrinking the bar would only move the positions that fail. The fix is
in the check, so it stops reporting by chance and keeps every real target-size finding.

- **76 UB.6** `fe/ux/check.js` `problems()` (6449): a `target-size` node is left out of the
  report when all of these hold, read in the page: (a) the node's own border box is at least 24 by
  24 px; (b) its `target-size` check has `data.messageKey` `partiallyObscured`; (c) every related
  node of that check lies inside `.save-bar`. Any other `target-size` node is reported as today
  (`target-size xN`, N counting the nodes kept), and so is every other rule. (The node's second,
  `target-offset` message is part of the same node and goes with it.)
- **76 UB.7** Probe: the UX check reports no `axe:` line for `model-profile-open`,
  `model-profile-pickers`, `model-profile-source-kept` and `model-profile-draft-plain-kept` at
  320 px, light and dark, in Chromium. A control made smaller than 24 px on purpose (inject
  `#model-profile-assets-toggle { min-height: 16px; height: 16px }` in a one-off copy) is still
  reported: the filter drops only the Save bar's overlap.

## 4. Not in this brief

- The check run also reports 74 NP.11 (the n-gram heads' boxes 2.2 to 2.3 px off the `h4` centre
  and a hidden-error group 47.4 px under its head): brief 74's slice, not these bugs.
- The wrapped client URL breaks mid-number ("…:236" + "00/v1") because `.assets dd .mono` carries
  `word-break: break-all` for paths (`index.css` 2393 to 2397, fe/DESIGN.md Value list). Advice
  for a next slice, low: render the URL with breaks after `/`, `:`, `.` and `]` (`BindLine`'s
  rule plus `/`) and keep `anywhere` as the last resort, so the port is never split. Not asked
  here: it changes how a value reads, not where it sits.
- When the URL wraps at 1280 px the button sits at the `dd`'s far right (x 1128) rather than just
  after the text (x 839 for the short URL), since the wrapped span takes the full width. Low; it
  goes away with the advice above for every URL up to the column's width.

## 5. Accessibility

- UB.1, UB.2: [1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow) (no two-dimensional scroll at
  320 CSS px), [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text) (200 %),
  [1.4.12 Text Spacing](https://www.w3.org/TR/WCAG22/#text-spacing). A `<wbr>` adds no character,
  so a screen reader reads the address as before and a copy of it is unchanged.
- UB.3 to UB.5: [1.3.1 Info and Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships)
  is unchanged (same `dt`/`dd`, same button name); the alignment is the visual rule of fe/DESIGN.md
  5.2 Value list. The button keeps 40 x 40 px
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)).
- UB.6, UB.7: [2.5.8 Target Size (Minimum)](https://www.w3.org/TR/WCAG22/#target-size-minimum),
  as decided in section 3; [2.4.11 Focus Not Obscured (Minimum)](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)
  stays met by the bar's scroll padding (unchanged).

## 6. Files

`fe/src/ServerForm.tsx` and `fe/src/BindChoice.tsx` (UB.1), `fe/src/index.css` (UB.3),
`fe/ux/check.js` (UB.6); tests beside them. `fe/DESIGN.md` amended (Bind choice, Value list, Save
bar). No string, no route, no API change.
