# Brief 135: the live traffic's tree folds (step 49, slice LT8)

Criteria are **LT135.n**; test names cite them so. One slice, page only (no bff, no gateway), after LT5 + LT7 and LT6b of brief 134. Read with briefs 132 (tree, lines, waves) and 134 (window, bar, counts): what this one does not name stays as they say.

**The user's words (2026-12-23)**: "nel live traffic aggiungi la possibilità di collassare ed espandere l'albero totale o i singoli rami" (fold and unfold the whole tree or its single branches), then "ricorda lo stato dei rami collassati" (remember which branches are folded).

## 1. Decisions

| Point | Decision, and why |
| --- | --- |
| **A branch** | A path with at least one row under it, Paths not known included. It is the only level with something beneath: a row is one model on one instance, a leaf, and the tree has no engine level. Adding one to fold it would change the tree the user chose |
| **What does not fold** | Clients and Gateway (the way every line starts), a path the gateway answers itself, and one that says "No model answers here": one line each, nothing to hide |
| **The whole tree** | Every branch folded: Clients, Gateway and one line per path stay, so the traffic is still seen |
| **A branch's control** | The disclosure the cards have (`fe/DESIGN.md` 5.2, Collapsed card): the path's name is the button, with `chevron-down` right after it. Only the look and the rules are reused: `Card` is a section with an `h3` |
| **The whole tree's control** | One button in the bar, "Collapse all" while any branch is open, "Expand all" once all are folded. In the bar because the tree scrolls and the bar does not. One, not the cards' two: with two the bar does not fit one row at the window's 960 px (estimate: about 1,000 px against 936). The price: with some folded, opening all takes two clicks |
| **Remembered** | In this browser, in `localStorage`, as the folded branches. Default: all open, and a branch never folded is open. The two switches of the bar stay not stored |

## 2. The controls

- **LT135.1 The branch's button.** In a path that folds, the `h2` holds only `button[type=button]` with what the `h2` holds today (the `code`, or `gateway-traffic-unknown-paths`) and `Icon` `chevron-down`, turned 180 degrees while open, with no transition.
  `aria-expanded` is `true` or `false`; `aria-controls` names the `ul`'s id only while it is open. The name is the path alone and never changes ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value), [APG Disclosure](https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/)). The `ul` keeps its name from the `h2`.
  The other paths keep a plain `h2`, with no button and no chevron.
- **LT135.2 Its look.** No border, fill or side padding, the heading's font, `--text`, 28 px high at least ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum) asks 24; the cards' 32 would make the node 41), the usual focus ring, whole inside the node. The path may break anywhere, the chevron stays beside it. An open path's node keeps its 38 px on one line. Only the button is pressed, not the rest of the node: its text stays selectable.
  Forced colours: the words and the chevron, which draws in `currentColor`, no rule of its own.
- **LT135.3 Folding.** Click, Enter or Space. The rows leave the DOM (not `hidden`: `.gateway-path > ul { display: grid }` would show them, and `draw` would measure them); the `ul` goes with them. Paths not known keeps its hint. Unfolding draws them as the last answer and the last frame say.
- **LT135.4 The whole tree.** `button.secondary#gateway-traffic-fold` in `.traffic-bar`, right after the `h1`, before `.gateway-routes-live`. Its words, with the `chevron-down` before them (turned 180 degrees for Collapse all: it closes upwards, as the cards' second button):
  - at least one branch on screen is open: `cards-collapse-all`; a press folds every one;
  - all are folded: `cards-expand-all`; a press opens every one.
  It has no `aria-expanded` nor `aria-pressed`: its words say what it does. With no branch on screen (loading, a message, off, not installed, no model) it is absent. It works with Live updates Off and after the session's end too.
- **LT135.5 Room.** At 960 and 1280 px, 100 % text, the bar is one row, at most 56 px. Below 45em the `h1` (`flex: 1 1 8rem`, in `.traffic-bar` only) shares its row with the button, at the right end; at 200 % text the button goes under it. No sideways scroll at 320 px ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- **LT135.6 Focus and place.** After a press the focus is on the button pressed, in every browser (set it: Safari does not focus a clicked button), also when the focus was on a link that folds away. The page sets no scroll place.
  When an answer leaves the focused branch's button without rows to fold, the focus goes to the `h1`, as for a link (LT134.10).
- **LT135.7 Tab.** Collapse all, Live updates, Animation, Sign in, the box, then in each path its button and, if open, its links ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- **LT135.8 Said.** A branch says its state by itself (`aria-expanded`). The whole tree: `gateway-traffic-all-folded` or `gateway-traffic-all-open` in the hidden `#gateway-routes-status`, through the page's `say` ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). Nothing else is new to hear: the board stays no live region.

## 3. What a folded branch says

- **LT135.9 In its node**, after the `h2` (and the hint), in this order, each an item that wraps whole:
  1. `span.gateway-fold-states`: one item per state its rows have, with how many rows, `gateway-traffic-fold-state` after `StateShape`, the words of the rows (`stateLabel`, or `gateway-routes-on-request` with its `data-word`). Order: failed, activating, deactivating, active, On request, inactive, any other. No zero.
  2. `span.muted` `gateway-traffic-fold-notes`, when a row has a reason (not answering, a switch that waits, blocked): how many rows have one. What it says is read by unfolding.
  3. `Serving`, 4. `Chips`, 5. the speed: LT135.10, .11.
  1 and 2 come from the last answer, so they are there with no frame, Live updates Off and after the session's end; 3 to 5 follow the frame and go with it (LT132.15, LT134.15). An open branch's node is as today.
- **LT135.10 The numbers.** The chips are the node's own counts **plus those of its rows**, kind by kind, "answered" included (LT132.19's rule on the sums). So a held request is counted once, wherever it stood. `Serving` is what the node says open; Paths not known, which says none open, sums its rows.
  Fixture: rows with 1 reading and 2 answering, one `queued` on the path: `3 serving`, `1 in`, `2 out`, `1 waiting`.
- **LT135.11 Tokens per second**, for each phase apart. The rows that count are those with `reading` or `working` above 0 for reading, `answering` or `working` for answering. **Every one of them has its rate: their sum**, in `gateway-traffic-speed-reading` or `-answering`. One has none (`null`): nothing for that phase, never a partial sum. No row: nothing.
  No "Last answer" and no token count (LT134.22) on a folded branch. In a `span.gateway-leaf-speed`, absent when empty.
  Fixture: 41.7 and 20.0 answering: `Answering 61.7 tokens/s`; 41.7 and `null`: none.
- **LT135.12 Its line.** One `gateway-line`, from Clients to its node; its rows' lines, waves and heads are gone. `data-state` by LT132.21 on the counts of LT135.10. The waves are those counts': in with `receiving` or `reading`, out with `answering`, wider above one request.
  A row's pulse (`sent` or `answered` grown) crosses the path's line in its place, one at a time per direction. `working` shows as the thick line and the chip: no ring.
- **LT135.13 At the press.** Lines and waves are drawn for the new layout before it is painted, with no other animation. A wave under way goes on in the new line; folding or unfolding makes no pulse by itself, and asks for no animation frame when nothing moves.
- **LT135.14 While folded.** A frame or an answer changes the node's words and never unfolds it, a model or an instance that comes included, an error included. A frame equal to the last changes nothing (LT132.23). Other branches do not change.
- **LT135.15 Height.** A folded node with two states and nothing served is 38 px on one line at 960 and 1280 px. With more it wraps, whole items, inside the box at 320 px and 200 % text.

## 4. Remembered

- **LT135.16 Where.** `localStorage['pai-cards:traffic']`, the cards' family and shape: a JSON list of the folded branches, by the endpoint as the gateway names it (`/v1/chat/completions`), `unknown` for Paths not known. That is the branch's stable id: a fixed address, never a name a user gives. No model, instance or id is in it, so a rename, a new model, a restart or an instance deleted and made again change nothing.
  It is this browser's, for whoever signs in, as the theme and the cards. A sign-out leaves it.
- **LT135.17 Read** once, at arrival, before the tree's first paint: no branch is seen closing. Missing, not a list of texts, or a read that throws: all open. A write that throws: folding works until the window is left. Two windows open at once: the last press wins, neither follows the other.
- **LT135.18 Lasts** through a reload, the window closed and opened again, a sign-in, the gateway off and on. A branch that goes and comes back (the path, or its last row) is as it was left; one never seen is open.
- **LT135.19 Written** at each press only, never by an answer:
  - a branch: its entry added or taken away, the others kept, those of paths not on screen included;
  - Collapse all: the branches on screen added, the others kept;
  - Expand all: an empty list, so nothing stays folded out of sight.
  An entry of a path the gateway no longer has stays and does nothing: the paths are a short fixed set, so nothing needs cleaning.
  `useCardMemory` is not used as it is: it drops the ids it does not know at the moment.

## 5. Strings (LT135.20)

| Key | English |
| --- | --- |
| `gateway-traffic-fold-state` (new) | `{0} {1}` (`2 Running`) |
| `gateway-traffic-fold-notes` (new) | `Notes: {0}` |
| `gateway-traffic-all-folded` (new) | `Every path is collapsed.` |
| `gateway-traffic-all-open` (new) | `Every path is expanded.` |

Reused: `cards-collapse-all`, `cards-expand-all` ("Collapse all", "Expand all"), the states and the figures' keys.

## 6. Pins that move

| Pin | Becomes |
| --- | --- |
| LT132.3, LT134.10: the `h2`'s only child is the `code` (`GatewayTree132`, "holds a node with an h2 in a code"; Paths not known's `h2`) | in a path with rows a `button` between them; the text is the same (LT135.1) |
| LT132.9 (a line per row), LT132.17, .18 (the node says only what no row carries), .20, .21, .25 | hold for an open branch; folded, LT135.10 to .12 |
| LT134.7 (the bar's children), LT134.19 (Tab), LT132.11 (the links' order) | LT135.4, .7 |
| Briefs 132 section 9 and 134 section 8: "a fold" out of scope | this brief |
| `HearthTokens` (min sizes: the button's 28 px), `Reflow` (classes: `gateway-fold-states`), `test/bff.ts` (strings; it already clears `pai-cards:*`) | their lists |

Tests that open the tree with nothing stored see it open: `GatewaySynopsis111`, `GatewaySynopsisLive111b`, `GatewaySwitching10c`, `GatewayTraffic132b`, `GatewayWaves132c`, `GatewayWindow134` do not move but for Tab order.

## 7. `fe/ux/check.js`

At `#/traffic`, 1280 and 320 px, light and dark, three browsers, axe, no sideways scroll.

| State | Shows |
| --- | --- |
| `traffic-folded` (`gwroutes=two`, `traffic=mix`, Animation Off, then Collapse all) | no `li.gateway-leaf`, the button reads Expand all, a node with states, serving, chips; still waves in and out |
| `traffic-folded-one` (same, one press on `/chat/completions`) | that branch closed, the others open, Collapse all |
| `traffic-folded-down` (`traffic-down`'s and `traffic-wait`'s answers, folded) | `1 Failed`; `Notes: 1` |
| `traffic-folded-many` (`traffic-many`, folded) | the counts of 20 rows |
| `traffic-folded-unknown` (`traffic-unknown`, folded) | the hint, the states, no `.gateway-serving` |

The `gateway-tree` probe gains: every branch button at least 28 px high, inside its node, the chevron centred on the name within 1 px (one line); at 1280 px a line ends at each path node's left edge, at half its height, within 1 px. Its bar limit of 56 px holds at 1280 px.
By eye at the review, on this node: 960 x 860 (the bar on one row), 480 px, 200 % text, forced colours, a real chat while its branch folds and unfolds, the wave carrying on, a reload and a reopened window.

## 8. What `fe/DESIGN.md` must gain (by the designer, at the review)

- 5.2, Traffic tree: a path with rows folds behind its name (the cards' disclosure in an `h2`); a folded one says states, notes, sums and known speeds, and carries its rows' waves; a sum only of figures all known; one whole-tree button in the bar, and why one.
- 5.2, Collapsed card: "Other pages do not collapse" gains "but the traffic window's tree", with its storage key and how unknown entries are kept.

## 9. Out of scope

An engine level, folding a row, the legend or the notes, a fold that opens by itself on an error, a keyboard shortcut, a filter, the switches remembered, the memory shared between browsers.

Sources: WCAG 2.2, https://www.w3.org/TR/WCAG22/; APG Disclosure, https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/; `CardControls.tsx`, `Card.tsx`, `GatewayTree.tsx`, `gatewayTraffic.ts`, `gatewayMotion.ts`, `index.css` as of 2026-12-23. Preferences: the button's place, one button, 38 px.
Estimates, to measure at the review: the bar's widths of section 1 and LT135.5. Unverified: Safari's focus on a click, from memory (LT135.6 holds without it).
