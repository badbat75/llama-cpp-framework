# Brief 92: the reason a button is off, as a tip on the button (user, 2026-12-16)

Criteria are numbered **92.n**; test names cite them so (`92.3`). No em-dashes. No new string key and no
changed text: the words are the words that exist. Edit no code in this brief; the coder and tester work from it.

User request (Italian, 2026-12-16): when a button is disabled, instead of writing the reason below it, can a
hint open on the button when you hover over it, with the same message?

Answer: yes, and the web UI already has the part. `fe/src/Hint.tsx` (`useHint`, `HintTip`) and the sheet's
`.hint-tip` / `.hint-box` (`fe/src/index.css`, ~3630) are the tip of brief 22 (22 D4.3, D4.13, D4.16 to D4.20)
that the list rows' trash can (`RowDelete.tsx`) and the Save bar's Delete (`SaveBar.tsx`) already use. Nothing
is added to `package.json` and no component or token is new. The slice moves two more buttons onto it and
takes their visible line away.

## 0. What exists

The tip, as the code and `fe/DESIGN.md` 5.2 ("Inactive", the Delete bullets) have it:

- A button that cannot act is `aria-disabled="true"`, never `disabled`, so it keeps the focus and stays in the
  tab sequence (2.1.1). Its reason is a visually hidden element the button names with `aria-describedby`
  (4.1.2, 1.3.1), so a screen reader says the reason after the name.
- On hover and on focus a `span.hint-tip` (`position: fixed`, `aria-hidden="true"`, placed by script under the
  button, above it near the bottom, right-aligned near the right edge, never past an 8 px gutter) shows the same
  words. It is the button's next sibling inside a `span.hint-box` that owns the pointer and focus handlers, so
  the pointer crosses no gap going onto it (1.4.13 hoverable). It stays until the pointer leaves the box and the
  tip, the focus leaves, Escape is pressed, or a `pointerdown` lands outside the box (1.4.13 persistent,
  dismissible; 22 D4.18).
- A tap (a click on a button that cannot act) shows the tip and acts never (22 D4.18, `RowDelete.tsx` onClick).
  A second tap on the button keeps it shown. A tap anywhere else hides it. Touch has no hover, so this is the
  touch path.
- The tip is `aria-hidden`: the description already carries the words, so a screen reader hears them once
  (22 D4.20).

Where a visible reason line still stands next to a button that is off: the inventory below.

## 1. Inventory: every reason drawn for a button that cannot act

Searched: every `aria-disabled` in `fe/src/*.tsx` (not tests), then the line, status or hint near it.

| # | Where (file, component) | Button | Visible reason today | Key | Decision |
|---|---|---|---|---|---|
| 1 | `InstancePage.tsx` ~626 to 646, the run row's Remove (`${uid}-remove`) | Remove, off while the instance is not stopped or failed | `<p id="${uid}-remove-reason">` under the row | `instance-remove-stop-first` "To remove this instance, stop it first." | **Tip.** The line goes; the id stays on a visually hidden element (92.1 to 92.8). |
| 2 | `ModelProfilePage.tsx` ~2770, the Save bar's Delete (`model-profile-delete`), a model profile that configurations still list | Delete | `<p id="model-profile-delete-blocked" className="muted">` in the bar (88.23: "not only a tooltip, so touch users read it") | `model-profile-delete-blocked` | **Tip only.** `SaveBar` already tips it; the line goes, the id stays on a visually hidden element. Touch is now served by the tap (92.9), which is what 88.23 wanted the line for. |
| 3 | `RowDelete.tsx` (both lists' trash cans), `SaveBar.tsx` Delete of a server or instance profile | Delete | none: tip already | `deleteReason`, `*-delete-blocked` | Unchanged. |
| 4 | `ModelProfilePage` Delete when the names did not load (`model-profile-names-status`), `ServerProfilePage` `reasonId: server-profile-names-status` | Delete | the page's names status line | `names-failed` | **Stays visible text.** It is also a status of the page (some names could not be read, rename and delete are affected), and it is read for its own sake, not only for the button. The tip repeats it on the button as today. |
| 5 | `BrowseFiles.tsx` ~308, Choose; `HfSearch.tsx` ~617, Choose | Choose (off until a file or quant is picked) | `BrowseFiles`: the dialog's status line is the description; `HfSearch`: none | status text | **Stays.** The line is the dialog's status (where to pick, what is listed, failure), not only a reason for the button. Unchanged. |
| 6 | `Instances.tsx` ~1519 and 1552, Create (off with no instance profile to pick) | Create | `<p>instance-new-no-instance-profile</p>` and the link `instance-new-profiles-link` | `instance-new-no-instance-profile` | **Stays.** The user needs it before they reach the button, and it carries the link that fixes it. |
| 7 | `InstanceProfilePage.tsx` ~996 and `InstanceProfileSection.tsx` ~313, Switch | Switch (off until a different profile is chosen) | `Hint` always open: `instance-profile-server-switch-hint`, `instance-profile-switch-hint` | those two | **Stays.** It is not a reason: it says what a Switch does, true when the button is on too. |
| 8 | `LogScreen.tsx` ~494 and 644, Download | Download (off while the tail is pending or a download runs) | `logs-download-filter-note` while a filter holds text | `logs-download-filter-note` | **Stays.** It is a note about what Download saves (the whole log), shown when Download is on. Not a reason. |
| 9 | `InstanceProfilePage.tsx` models-empty Notice, `unfit-*` lines | none (about the profile) | `instance-profile-models-empty` | | Not a button's reason. Unchanged. |
| 10 | The rest of the `aria-disabled` buttons (`busy`, `sending`, `saving`, `running`, `!dirty`: Save, Discard, Create, Cancel, Confirm, Copy, Read again, Move up/down at an end, run verbs by state, `+` while a key shows) | | none | | **Out of scope.** Their reason is "a write is running" (said by the status line beside them) or "nothing to do", and no line stands to be replaced. See "For a later brief" below. |

So the slice is two buttons: 1 and 2. The rule for the rest is in `fe/DESIGN.md` (5.2, "Reason tip"): a line
that is the button's reason and nothing else becomes the tip; a line that is a status, a note on what the
button does, or something needed before the button, stays.

## 2. Criteria

### The Remove of an instance (row 1)

- **92.1** The instance page's Remove, while it cannot act, sits in a `span.hint-box` and shows a `.hint-tip`
  holding `instance-remove-stop-first` on hover and on focus, as the list's trash can does. The tip is the
  button's next sibling inside the box; the box carries the same handlers as `RowDelete.tsx` (mouseover,
  mouseout, mouseleave, focus, blur, Escape). The coder may lift the box and its handlers into one shared
  piece of `Hint.tsx` instead of copying `RowDelete`'s; the tests pin behaviour, not the piece (1.4.13).
- **92.2** The line `<p id="${uid}-remove-reason">` is no longer seen. The element stays in the DOM with the
  same id and the same words, `className="visually-hidden"`, and the button keeps
  `aria-describedby="${uid}-remove-reason"` while it cannot act (4.1.2, 1.3.1). The accessible description of
  the button is still `instance-remove-stop-first`. No visible text of the page equals it any more except the
  tip while it is open.
- **92.3** The tip is `aria-hidden="true"`, has no role and is no live region (22 D4.20): the reason is
  announced once, as the button's description. Showing or hiding the tip announces nothing (4.1.3).
- **92.4** (user ruling 2026-12-16, "non esc per favore") A tip opened by the pointer closes when the pointer
  leaves the button's area, and by no key: the Remove's tip has no Escape handler for the hover case. A tip
  opened by keyboard focus closes on blur. Escape closes only a tip opened by a touch tap (92.9), with a tap
  elsewhere. "The button's area" is the box (button plus its tip, 92.5), so the pointer can still reach the tip.
  WCAG 1.4.13 lets the tip be dismissed without moving the pointer or the focus only "unless the additional
  content ... does not obscure or replace other content"
  ([w3.org](https://www.w3.org/TR/WCAG22/#content-on-hover-or-focus)), so the ruling holds for Remove only if
  the tip covers no other content. 92.4a says where it opens to cover none.
- **92.4a** Placement of the Remove's tip: on the row of the verbs, to the inline end of the button (the row
  has free space there at 1280 px, as Remove is the last verb), a gap of 0 so the pointer crosses nothing. When
  that side has no room for the tip's width (320 px, a narrow main), it opens below the row, over the page's
  `.run-status` line, which holds no text while Remove is off for a running instance (the status line speaks
  after an action; unverified for the poll's "starting" states: the designer measures it, UX state 4). The UX
  check asserts the tip's rect meets no visible text element of `main` at 1280 and 320 px. Where a state
  fails it (text under the tip), that state keeps Escape as its dismiss, 1.4.13 gives no exception there, and
  the review reports it to the user. `HintTip` gets one optional placement (`side="end"`, default as now);
  the coder adds nothing else.
- **92.4b** The tips that already cover content, the list rows' trash can and the Save bar's Delete, close with
  Escape or with a click (pointerdown) outside the box, and also when the pointer or the focus leaves the area
  as for the others (user, 2026-12-16: "ok esc o click fuori dal box va bene?", answered yes). Escape keeps
  1.4.13's dismissible for them since they obscure content. Tests 22 D4.3 and D4.18 stay.
- **92.5** The pointer can move from the button onto the tip without the tip closing, and the tip stays while
  the pointer is on either; it closes when the pointer leaves both and on blur (1.4.13 hoverable, persistent;
  persistent: stays until the pointer leaves, focus leaves, or a tap elsewhere, never on a timer).
- **92.6** The tip opens by keyboard: Tab onto the off Remove shows it (it is focusable), Shift+Tab or Tab off
  hides it (2.1.1, 1.4.13).
- **92.7** When the polled state makes Remove able to act (the instance became stopped or failed) while the tip
  shows, the tip is gone, `aria-disabled` and `aria-describedby` are gone, and no tip opens on hover or focus
  afterwards. When the instance starts running again the tip works again. (`useHint(cannotAct, box)` gates
  `show`; the coder also hides an open tip when `cannotAct` turns false.)
- **92.8** Layout: Remove keeps its place in the row (`.run-remove`: `--danger` text, `--space-5` before it, the
  last of the row), its size and its centre line against the other verbs within 1 px at 1280 and 320 px. The
  `--space-5` moves from the button to the box if the box becomes the row's child; the row must not gain a gap
  or lose one. The page below the row moves up by the height of the removed line (that is the point); showing
  the tip moves nothing, since it is `position: fixed` (22 D4.16). At 320 px the tip stays inside the viewport
  with its 8 px gutter, right-aligned to the button when it would pass the edge (1.4.10, 22 D4.17).

### Touch and the model profile's Delete (row 2)

- **92.9** A tap on a button that cannot act shows its tip and does nothing else: for Remove, no Confirm opens
  and nothing is sent (the handler already returns on `!removableNow`; it also calls `hint.show()`), as the
  trash can does (`RowDelete.tsx` onClick, 22 D4.18). A second tap keeps the tip shown; a tap elsewhere hides
  it. Say this at 320 px in the UX state with `hasTouch` or a click, since hover does not exist there.
- **92.10** The model profile page's Delete, when configurations still list the profile
  (`shadows.length > 0`, names loaded), shows no `p.muted` line in the Save bar. The element
  `id="model-profile-delete-blocked"` stays (it is `deleteReasonId`, the Delete's `aria-describedby`) as a
  visually hidden paragraph with `model-profile-delete-blocked`, and the Delete's tip shows the same words on
  hover and on focus, as before (`SaveBar` already does). The Delete keeps `aria-disabled="true"`. Where the
  reason names a "list above", the Configurations note above the bar still lists them; check it stays in the
  viewport context at 320 px (the words do not depend on the line being under the button).
- **92.11** The names-failed branch of the same Delete (`model-profile-names-status`) is unchanged: its line is
  a status and stays (row 4).

### Everything else

- **92.12** Rows 3 to 9 of the inventory are not touched: their lines, ids and tests stay as they are.
- **92.13** Look: the tip is the existing `.hint-tip` with its tokens (`--surface` fill, `--control` edge,
  `--text`, the lift shadow, at most 16rem and `100vw - 16px`), unchanged in light, dark and forced colours.
  Contrast of its text and edge is the already measured one (5.1; 1.4.3, 1.4.11). Reduced motion keeps the 150
  ms fade off (`prefers-reduced-motion`, 2.3.3 is AAA; it is the sheet's rule, unchanged).
- **92.14** No text changes: `instance-remove-stop-first` and `model-profile-delete-blocked` keep their words
  (`NodeLink34.test.tsx` NL.11 pins the first). No key is added and none is removed.
- **92.15** Not a tooltip role: the tip keeps no `role="tooltip"` (it is `aria-hidden` and the description
  does the reading, as in 22 D4.20). Reason: a `role="tooltip"` node that is hidden from the tree adds nothing,
  and the description already reaches the reader.

## 3. Tests to amend and add

Amend (they pin the visible line):

- `fe/src/Instances17c.test.tsx` ~1011 (`16 17c.6a`): the test says the reason is "a line under the row" and
  asserts `before(runRow(main), reason)`. Keep the description assertions (the id resolves, the words equal
  `instance-remove-stop-first`, the state follows the poll), and replace the "line under the row" assertion
  with "no visible line": the element has `visually-hidden`. Lines ~1419 and ~1471 list the key and the line;
  read them and keep what still holds.
- `fe/src/ModelProfilePageIP5.test.tsx` ~436, `Shadows88cModel.test.tsx` ~111, `Shadows88c.test.tsx` ~310,
  `InstanceProfileTable90b.test.tsx` ~383: they cite `model-profile-delete-blocked`; each that asserts a visible
  `p.muted` line asserts a visually hidden element and a tip instead.
- `fe/src/Shadows88cUx.test.ts` 88.30 (~100): the state's `wait` of the visible line moves (below).

Add (one behaviour each, cheapest test):

- 92.1, 92.5, 92.6 on the instance page: hover and focus show `.hint-tip` with the key's words; the tip is the
  button's next sibling in a `.hint-box`.
- 92.2, 92.3: the description (`aria-describedby` resolved) equals the key; the tip is `aria-hidden`, has no role.
- 92.4: hover then leave closes it; Escape does NOT close a hover or focus tip of Remove; Escape closes a tap-opened one; blur closes a focus one. 92.4a: the tip's rect meets no text of the page (jsdom cannot; the UX check does).
- 92.7: the polled state turning to stopped removes the tip and the attributes.
- 92.9: click on the off Remove opens no Confirm, sends nothing, shows the tip; click on the page elsewhere hides it.
- 92.10: the model profile page: no visible reason `p` in the bar, the hidden `p#model-profile-delete-blocked`
  holds the words and is the Delete's description.
- The sheet: `.run-remove`'s spacing and `HearthTokens.test.ts` H1a.12 (it freezes every `min-height` and
  `min-width` of the sheet): if the coder adds a rule, amend the guard by name.

## 4. UX check (`fe/ux/check.js`, `fe/ux/stub.py`; the designer's)

States to add (light and dark, 1280 and 320 px, all three engines, as every state, with axe):

- `instance-remove-tip`: an instance that is running (the stub's `inst=` parameter for a running state, as
  `instance-remove` uses `inst=inactive&removable=1`), `#/instances/default`. `expect`: the Remove is
  `aria-disabled="true"`, the heading. `focus: { on: <the Remove>, then: 'main .hint-tip' }`, as
  `server-profile-delete-disabled` and `model-profile-delete-tip` do. Read the tip's words and check inside the
  viewport at 320 px and at 200 % text.
- `instance-remove-tip-hover`: the same, opened by hover instead of focus (a `hover` step, if the harness has
  one; if it has none, ask the coder for the verb before the check rather than faking it by focus).
- `instance-remove-tip-leave`: hover, then move the pointer away: the tip is gone. A tap state (below) then Escape: gone.
- `instance-remove-tip-tap`: 320 px, a click (a tap) on the off Remove: the tip is shown and no Confirm group
  exists.

State to amend:

- `model-profiles`/`model-profile-shadows` (`check.js` ~1740): `{ wait: 'main p:has-text("<delete-blocked>")' }`
  changes. The text is no longer visible without the tip: wait for the Delete `aria-disabled` and open the tip
  by focus, as `model-profile-delete-tip` (~2640) does, then assert its words. `Shadows88cUx.test.ts` 88.30
  then reads the new wait.

Review looks (screenshots, 1280 and 320 px): the run row of a running instance before and after (Remove's
place, the room left by the line, the status line under the row); the tip open under the Remove, its edge
distinct from the page in dark and in forced colours; the tip not covering the Remove (2.4.11) or leaving the
viewport.

- **92.4c** (user rule, 2026-12-16: a covering tip closes with Escape or a click outside) The Remove's Escape follows
  its placement: at the inline end (1280 px, `side="end"`), where the tip covers nothing, Escape closes only a
  tap-opened tip; in the fallback below the row (320 px), where it covers the "Show log" link, Escape and a
  pointerdown outside the box close a hover, focus or tap tip alike. Pinned by the states
  `instance-remove-tip-hover` and `-leave`.

## 5. Out of scope

- The buttons whose reason is "a write is running" or "nothing to save" (inventory row 10): they have no line
  to replace, and a tip saying "Saving..." on a Save the user just pressed adds a second place to read what the
  status line already says.
- Any change to wording, to the tip's look or to its placement rules.
- `pai-config` has no such tip (the GUI has its own tooltip toolkit); nothing to agree on beyond the words,
  which are unchanged.

## 6. For a later brief (advice, not asked)

1. **Run verbs by state.** Start, Stop and Restart are inactive by state (`inactiveIn`) with no reason at
   all; only the instance's state says why. A tip ("Already running", "Stopped: nothing to stop") on each
   would serve a screen-reader user, who today hears "dimmed" with no reason, and a pointer user. It needs new
   strings, so it is its own slice. Ranked first.
2. **Move up and Move down at an end** (`GpuSplit.tsx`), **Switch** while no other profile is chosen, **Choose**
   in the two dialogs while nothing is picked: the same, a one-line reason each.
3. **Discoverability of the tip.** A pointer user learns it exists only by hovering. The inactive look (dashed
   edge, hatch, `cursor: not-allowed`) is the cue; leave it, and watch whether the user asks for more.

## 7. User answers (2026-12-16)

1. Model profile Delete: "Hint only". The visible line goes (88.23 reversed), the reason stays as the hidden
   description and the tip (92.10).
2. Trash can and page Delete: Escape or a click outside the box closes them (92.4b).
3. Not answered: a tap is enough on a phone, one design for all widths (default taken).
