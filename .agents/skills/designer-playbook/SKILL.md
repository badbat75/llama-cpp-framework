---
name: designer-playbook
description: How the designer designs the web UI and its user experience in this project, and the pitfalls met so far. Use when writing a design brief, reviewing a UI slice or editing fe/DESIGN.md.
---

Rules are in `AGENTS.md` and the role in `.opencode/agents/designer.md`. Format of this file:
`AGENTS.md`, under "Skills".

## How to

### Writing a brief

- Name every text the page shows as a key in `fe/src/strings/en_US.json` with its English text, never
  inline (the project's "No user-visible text in the code"); numbers, units, acronyms and paths stay out
  of the strings. No em-dashes in briefs, `fe/DESIGN.md` and proposed texts. `fe/DESIGN.md` bullet
  continuations indent two spaces, not three (the read tool's line prefix makes three look right).
- Split a big slice: more than ~12
  criteria is too many for one tester and coder. The first sub-slice settles every shared rule, the rest are field tables (key, label
  key with toml line, hint, control, absent value, enable rule), each in its own brief file so the
  tester reads only that (`fe/briefs/02e-model-profile-cards.md`).
- A brief that says "join the read in flight" must name which reads may not join.
- A brief that sets a size amends the guard by name: `fe/src/HearthTokens.test.ts` H1a.12 freezes every
  min-height and min-width in the sheet, as it does the classes the tokens declare.
- Adding a nav entry ripples into every test that lists the nav's links in order (`App`,
  `ModelProfiles`, `ProfilesNav`, `HearthNav`, `NodeNav`, `HearthIcons`): name them in the brief.
- Before numbering a criterion, grep `fe/src` for the prefix: ids collide across briefs (brief 16's test
  names cite `16 17a.n`, brief 20's `20 N.n`).
- Destructive actions use Confirm in place, not a dialog (coordinator, 2026-11-21); creates use the
  Create form in place; a write that needs a restart shows the Restart offer (`fe/DESIGN.md` 5.2).
  `pai` has no server profile pool, instance create or assignment: the web is first.
- Long labels in a chip: one line with an ellipsis, wrapping only as the last resort (user,
  2026-11-21).
- A link whose visible words need a word of context to be heard right (`default · qwen-27b`) keeps the
  visible part `aria-hidden` and a visually hidden phrase in its place, every visible word still in the
  name in order (2.5.3).
- React 19 features have their jobs in `fe/DESIGN.md` 5.3 (optimistic writes, pending states, deferred
  filtering, portals only past a clipping ancestor).
- Who acts through the bff is decided (`PLAN.md` step 10): the user signs in with their OS account and
  the manager applies its rules to them. Errors follow the contract: `{key, args}` with a strings key
  (`fe/briefs/api-contract.md`).
- Model profiles are shared by every instance of an engine, the manager reads the model profile files
  without asking for a right. A profile's engine is the file that holds it.
- Before proposing a bff reply, check what it links: `pai-bff` links `pai-core` only (`ReadFile`,
  `ini::parse_sections`; the `; url =` reader is `pai_core::ini::project_url_of`), while the model
  profile logic (`listed_in`, the spec-type helpers) is private to `pai-app`. Say which helper the bff
  must move or redo.

### Seeing a slice rendered

- To see a slice before the bff has its routes: `npm --prefix fe run build`, copy `fe/dist` to the
  scratchpad and add the API replies as static files (`api/session`, `api/version`,
  `api/instances/index.html` since `instances` is also a folder, `api/instances/<id>/server`), served on
  127.0.0.1 by a small Python server.
- Firefox here is a snap: its `--profile` and screenshot paths must be under `~/snap/firefox/common/`
  (it cannot see `/tmp`), and deleting that folder afterwards may be refused by the permission check:
  tell the user. `--headless --screenshot` shoots at the load event, before the fetches answer: add to
  the copied `index.html` an `<img>` the server answers after 2 s. Dark mode: `user.js` with
  `ui.systemUsesDarkTheme` 1.
- Forced colours: set `browser.display.document_color_use` to 2 in the profile, and remove it from
  `prefs.js` after.
- Text at 200 %: inject `html { font-size: 200% !important }` (every size is in `rem`; equals Firefox's
  real 32 px default, `font.size.variable.x-western`).
- A web UI slice needs the UX check of the touched pages' states only, never the whole suite (user, 2026-12-23, in place of the full run of 2026-12-17); a full run is for a release. Select with `UX_STATES=<name>,<prefix>*` (a `*` only at the end; name a middle-pattern family one by one) (and `UX_BROWSERS`), never a filtered copy of check.js. A full run is 309 states per browser, three browsers x `UX_SHARDS` workers; run full checks with `UX_SHARDS=16` (the cap is 32, but the run is CPU-bound: 8 per browser took 617 s for 5598 checks, 16 took ~565 s for 5742, ~11% faster per check, with the load at 23 on 24 cores; user 2026-12-17; ~55 min before the shards, M36b). It prints a `progress:` line per state and failure lines live and always ends with its `summary:` line (normal, throw and signal paths; only SIGKILL escapes), a hung engine failing its setup on a 120 s bound with one line (WebKit on this machine does). Elapsed time and a truncated tail are no death proof: read the summary and the file's mtime. Run `node check.js` (cwd `fe/ux`) under `timeout --foreground --kill-after=30 3300`, not the npm script: `timeout` on npm orphans `node` (npm forwards no SIGTERM) and the orphan doubles the next run. Send it to a file (`> build/ux-review/<slice>/check.txt`); the stub's BrokenPipe tracebacks are noise. A hung WebKit `newPage` is a MiniBrowser segfault in the system libatk-bridge at launch (dmesg names the faulting library), not a page stall: launch webkit with `NO_AT_BRIDGE=1` (S24, 2026-12-15); the GPU env vars do not help.
- Stop every stub or server you start before you report (`kill <pid>` of the one you launched, never by
  pattern), and start none in the background that you would wait on.
- The full matrix can die mid-run on a loaded machine (per-engine `check threw: ... Target page, context or browser has been closed` lines, zero state lines): read those aborts as infrastructure, verify one state by temporarily filtering `STATES` and running `node check.js` directly under `timeout --foreground --kill-after`, one browser at a time (patch `BROWSERS` in a copy: a three-browser run on a machine where one engine hangs looks exactly like a slice failure, 2026-12-15), and rerun the matrix on an idle machine (2026-12-15).
- A check.js marker constant built on a strings key takes `?.` (`S[key]?.replace(...)`): an absent key
  then fails its one state on the "undefined" marker as the comment promises, a bare `.replace`/`.split`
  dies at module load and kills every state (S25, 2026-12-15).

### Driving and measuring a page

- Clicks and focus: `/snap/bin/geckodriver` over plain WebDriver HTTP from a Python script against a
  scripted stub server (the tester playbook has the calls). A headless window cannot go below 500 CSS
  px, so check 375 px inside an iframe; check 2.4.11 (focus not obscured) by tabbing and comparing each
  focused element's rect with the sticky bar's.
- Reply shapes the stub lacks need no new stub: `page.route('**/api/node', (r) => r.fulfill({ json }))`
  (`build/ux-review/an5.js`: About, Node info, muted words, held read, Tab order, the 320 menu, 3
  engines x 1280/320 x themes x 200 %, about 9 minutes: run it in the foreground with a generous
  timeout, or it is moved to the background and must be waited on).
- Loading states: hold replies with `page.route('**/api/**')` and a delay, `/api/session` let through to
  see each page's own (`build/ux-review/ux17.js` shoots every page settled and loading). The stub serves
  one model profile document only, its id in `fe/ux/check.js`.
- Any 422 of a model profile, on the page's save and on the list's switch alike: `stub9.py`
  `/__set?pput=json&pcode=422&pbody=<json>` (it matches every `PUT /api/profiles/model/...`);
  `build/ux-review/m1.js` drives both surfaces in 3 engines at 1280 and 320 px and logs alerts, focus,
  `aria-invalid`, the re-read and sideways scroll. Do not run it beside the UX check: it doubles its time.
- One-off measurement scripts live in `build/ux-review/` (tables, chips, GPU card, tags); write a new
  one per question, never extend an old state's script for another slice's.
- Lucide shapes can be checked without `node_modules`:
  `curl -s https://unpkg.com/lucide-static@1.74.0/icons/<name>.svg` (the version `Icon.tsx` copies from).

- Apply `fe/DESIGN.md` principles 6 to 14 to every brief unasked: actions at the top and sticky; at
  most 2 clicks from the Overview for a common task (shortcut on the row or tile); list add and
  remove as `+` and `x`, delete as a `−` on each list row (disabled with a tip when it cannot act) and as text in the page's Save bar; `--space-3` between a list and its
  control; status beside its control; relations shown on lists; empty states with their next action;
  the instance's address; sizes as numbers, measured.

- A review also checks composition against a screenshot, not only that nothing moves and that axe
  passes. Take a full-page PNG at 1280 and 320 px (`page.screenshot`), look at it, and measure:
  - every control's centre against its row's or line's centre (within 1 px);
  - where each control sits in its column;
  - each column's width against its content;
  - the empty space at a row's end.
  `build/ux-review/lists-shots.js` is the model (user, 2026-11-25: nothing had pinned these).

## Pitfalls
- A `.field` fieldset's later children land in the label column: a field with stacked content needs one column wrapper after its legend, and a `.check-list` label's text its own span. Measure an advised CSS fix by injection before proposing it.
- A media block that sits above the base rule of the same selector loses to it (same specificity, later wins):
  `.model-profiles td:first-child .muted` never showed at 320 px for that reason. jsdom cannot see it: read
  the computed `display` in a browser for every narrow-width rule a brief names.
- An absolutely positioned `th` (a visually hidden header) still shifts the header row against the body
  in Chromium: measure each `th`'s left and right against its column's `td` at 320 px.
- `display: flex` on a `td` makes it a flex box, not a table cell: `vertical-align` stops applying
  and its content sits at the top. Brief a wrapper inside the cell instead.
- `page.addStyleTag` puts a candidate CSS fix last in the cascade, so it wins ties the real
  sheet would lose: prepend it to `head` (or raise its specificity) before naming it as measured.
- A floating tip or popup inside a table's `.table-scroll` (overflow-x auto, so it clips both axes)
  is cut off if `absolute`; brief it `position: fixed` placed by script (or `popover`): in the flow
  it resizes the row and shifts the table (user, 2026-11-25). In a review, measure
  its right edge against the scroll box and move the pointer from the control onto it (1.4.13).
- The stub's default `key=withheld` makes the `default` server profile page show
  `server-load-failed`; set `key=set` to render it.
- jsdom applies no CSS, so check specificity by eye: `input[type='text']` (0,1,1) with `font: inherit`
  beats a class such as `.mono` (0,1,0).
- Playwright's WebKit does not scroll a control into view on a script `focus()` (checkbox and text input
  alike), Chromium does: a focus-after-refusal check at 320 px must read the focused element's rect per
  engine, and whether real Safari behaves the same is unverified.
- In Playwright, `goto` to the same hash URL does not reload: open a new page per scenario
  (`build/ux-review/c2.js`, `c2long.js` for a long option).
- Firefox makes an overflowing scroll box its own Tab stop.
- A closed native `select` fires `change` on each arrow key (Chromium, Firefox): a select whose change
  would write (a server profile switch) needs an explicit button.
- Before writing "wraps by the body's `break-word`" in a brief, check the parent: in a flex or grid item
  `break-word` leaves the min-content at the longest word (`fe/DESIGN.md`, the wrapping section), so a
  long unbroken value needs `anywhere` on that item (`.tile-facts dd` measured 18 px sideways at 320).
- In a `display: flex` label, an id span with `overflow-wrap: anywhere` shrinks to one character per
  line before the name beside it wraps ("CUD/A0" at 1280 px): put id and name in one inline span, or let
  the label wrap.
- In a wrapping flex row, a field's visible label and its input must be one flex item (a wrapper span),
  or the label ends one line and the input starts the next (`build/ux-review/gd1.js states` shoots it).
- `.field-control` is a wrapping flex row: anything a brief puts "under the row" inside it needs
  `flex-basis: 100%` and, if it holds user labels, `min-width: 0` plus `overflow-wrap: anywhere`; say so
  in the brief (a 32-character option once scrolled 267 px).
- In a wrapping flex pill (`.nav a:has(> .icon)`), a text item with no flex basis drops whole onto its
  own line under the icon as soon as its max-content is wider than the space left, and `min-width: 0`
  alone does not stop it: `flex: 1 1 4rem` keeps it beside the icon at 100 % and lets it move under at
  200 %, as H8a.5 does.
- The GPU card's blocks, Auto and malformed lines sit in a `.field` grid of two columns from 720 px: a
  new direct child of a fieldset that is a `.field` takes a grid cell and can push the list into the
  200 px label column, so measure the children's x at 1280 px.
- Every `button` has `min-height: var(--control-h)` (40 px), so an icon button inside a chip or pill
  needs its own min-height.
- An overlay over a chip must leave its x uncovered, or 1.4.13's "hoverable" fights the click; a cut
  chip already spans the row, so an overlay of the chip's width stays in the viewport.
- An `em` media query follows the browser's text size, not the page's: `@media (max-width: 15em)` catches
  large text on a narrow screen, and an injected `html { font-size: 200% }` does not trigger it.
- Before asking for a portal, grep `fe/src/index.css` for `overflow` on the overlay's ancestors.
- The manager's memory check (`model-profile-over-memory`) estimates from the model header, `ctx-size`
  and `cache-type-k`/`-v` only, all layers on GPU (`service.rs` `estimated_of`): advice that names GPU
  layers or MoE CPU layers would not clear it, so read the check before writing a fix.
- `-ot` devices match exactly (llama.cpp looks buffer types up by exact name), unlike `device`,
  `device-draft` and `mmproj-device` (case-insensitive); a `,` or `=` inside a rule is a
  refusal at Save on the web.
- The browser's `RegExp` is a newer ECMAScript than `std::regex` (ES3: no lookbehind, no named groups,
  cppreference), so counts made in the page are advice.
- A web editor whose kind depends on its own typing (a weight field becoming a slider once the
  `tensor-split` vector is explicit) loses the focus, so keep the kind tied to controls elsewhere and
  hide editors while the facts read is pending (the `n-gpu-layers` range is 0..block_count while the
  layout's places are block_count + 1, the output layer: `pai-app` `gpu_split.rs`).
- The labels in use across the node are `GET /api/instances` items' `tags`/`instanceTags` plus
  `GET /api/profiles/server` rows' `tags`; an icon-only button keeps its words in a visually hidden span.
- A tile's chips take no Tab stop because its link leads to a page showing every tag whole: chips
  elsewhere need that page too, or text.
- UX-check selectors: `:text-is`/`:has-text` match the deepest element with the text, so `legend:text-is("X")` finds nothing when the legend wraps a span (`fieldset:has(> legend :text-is("X"))`); a picker's textbox and its buttons sit in sibling `.field` blocks, not in the radio fieldset (`.field:has(label:text-is(...))`); spacing probes read element boxes, never `Range` rects (half-leading adds ~2 px); a bare block wrapper around an inline-flex control (`label.check`) measures taller than the control by the line box's leading (30.8 vs 26.3 px): pin the control's box inside the wrapper and the wrapper's band against siblings, never wrapper height == control height (2026-12-14).
- Before making a model profile key editable, check the save's accepted list (`api-contract.md`
  "Accepted keys", `WEB_MODEL_PROFILE_KEYS`): a key outside it is 400, so the brief names the bff
  change first. The profile document has no `assignments`; only the list rows do.
- The user had to ask for the + spacing, list icons, delete beside the status and actions on top: a
  brief that passes axe-core can still fail the user; check the brief against principles 6 to 14.
- Playwright's `click` waits
  forever on an `aria-disabled` button; use `click({ force: true })` to check that a switched-off
  control sends nothing.
- Do not ask for `overflow-wrap: normal` (or `break-word`) on a table cell to stop mid-word breaks:
  only `anywhere` lowers the cell's min-content, so a long id without a break point keeps the table in
  its box at 320 px (CSS Text 3 `overflow-wrap`); the same goes for `nowrap` on a link holding an id.
- A nav label wider than bold "Model profiles" drops under its icon in the 224 px column (H8a.5's wrap):
  brief a nav entry with its measured height (`build/ux-review/ip6a/nav.js` injects a column width).
- The node page's live GPU rows come from `GET /api/node/metrics` (brief 70), not `/api/node`'s `memory` (brief 52, removed by 73): read newer briefs first. In `fe/ux/check.js`: an `expect` `count` asserts at least n, not exactly (2026-12-13); `then:` is `locator(sel).first().waitFor` (first DOM-order match, visible), so a new visible control before existing ones breaks a state's chain, put it after (2026-12-14); an `expect` is read before `opens`, so content the chain creates belongs in the chain's `wait` steps; the chain has no select verb, a `script` step sets a select through the prototype's value setter and a bubbling `change` (2026-12-15); to prove a select offers a given option, set it in a `script` step and press the verb: the refusal's words in a `wait` prove the option existed, an empty selection answering the page's choose error failing the state as a finding instead; an option's TEXT is pinned through the select's own textContent (`select:has-text("...")`), an `option:` selector never matches, hidden, and `then`/`wait` wait visible (2026-12-15).
- A new UX-check state on the instance profile add form needs a stub profile that lists entries
  (`default` or `coder`): `office` lists nothing, so new form content renders nothing there and the
  state proves nothing (2026-12-14).
- Measuring with injected CSS (`addStyleTag`, a `<style>` from `evaluate`) is blocked by the page's CSP (`style-src 'self'`) unless the Playwright context has `bypassCSP: true`, and fails silently: a 200% pass without it measures 100%.
- The UX check's text waits miss layout: a clipped or shredded line passes axe and every expect. Look at the screenshots of each touched state, and ask for a probe (scrollWidth vs clientWidth) in the state (86c).
- A check.js edit that throws at load (a stub-only constant such as MANY_ID) kills the whole matrix with no `summary:` line: run one state (`UX_STATES=<new state> UX_BROWSERS=chromium`) after every check.js edit, and never run a patched copy; send the defect back.
- A CSS rule scoped to a container class (`.assets textarea`) silently misses a control rendered outside it, and jsdom rule reads cannot see that: probe the computed style of every new rule in a browser.
- A UX state for a marked or errored row: check the row's card is not folded by default (`useCardMemory`), and a `select:` step fails on a select a ticked Default box disables (`wait` for `select:has-text(...)` to prove an option). Before briefing "refuse Save like the other required keys", read what the page does for them today (the Strata model profile shows a Notice and saves).
- A list beside a checkbox goes after its `label` (phrasing content only), named by the box's `aria-describedby`; a block `li` breaks a long name with the inherited `break-word` (measure, do not ask for `anywhere`); a probe aligning a list with text reads the first `li`'s box, not the padded `ul` (113).
- "Named as the list names it" must spell the fallback chain; check fixtures against the manager's JSON; grep briefs 80 and 120 before triaging old advice.
- A stick-to-end scroll box needs a browser check of late fonts, a resize and a filter cleared, not only of appended lines (Firefox at 320 px arrived 40 px short).
- Check that a module `fe/DESIGN.md` names exists in `fe/src` before a brief reuses it (`CopyValue.tsx` was specified and never built).
- `.check` is a wrapping flex row: a label longer than its line drops whole under its box and the UX check stays green. A brief with names in a checkbox label asks for `nowrap` plus `overflow-wrap: anywhere`, and its UX state uses the longest real case (three names), not one. `.check-list > li > .check` is (0,2,1): a section's override needs `label.check`; test a proposed rule with its real selector in the served sheet, not injected under `html #id`.
- A Strata configuration can hold keys with no field on its page (`expert-profile-learn`): a brief that sends a refusal to "its row" names a fallback control.
- A line beside a state badge is reviewed with the state the manager really reports in that phase (`activating`, `deactivating`; the stub too), and its words are checked against the manager's timers.
- A brief for a page that follows live data says what happens while hidden, at the session's 30 min idle end and at the browser's 6 connections per address.
- When a fixed-scale chart is added beside a meter of the same figure, brief the chart in the meter's place, not both.
- A plain `<p>` in `.field-control` sits beside the control at 1280 px: a line meant to stand under it needs `field-hint`; the UX check does not see the difference.
- Test a stick-to-end box with steps smaller than its slack (10 px wheel, ArrowUp) in all 3 browsers: one big wheel step hides a snap-back.
- Test "On again at the end" with a filter that hides the new lines while old ones are dropped: scroll anchoring looks like the reader scrolling down.
- The stub keeps no On request write, so the next list read undoes it: to review a change, switch `turns=` through `/__set` when the PUT goes out.
- A new select option or page state goes in `fe/ux/check.js` with the slice.
- Before briefing a row for a Strata flag, read what the program does with it.
- `default-words-fit` misses a unit pushed away from its words, and the UX check's 200 % text does not trigger rem or em media queries (`--blink-settings=defaultFontSize=32` does).
- Draw a sketch with this node's real name lengths, and time its layout with 20 models.
- When a constant becomes a setting, grep `en_US.json` for its value in words ("2 minutes"). A UX probe that reads a previous sibling skips hidden ones; a fixed row height holds only for a one-line name, checked in all three browsers.
- A brief that hides a list says to unmount it, or names the `[hidden]` rule: a `display: grid` in the sheet (`.gateway-path > ul`) beats the `hidden` attribute.
- A chart of sparse work takes its time ends from the range, not from its first and last points, and its average from the sums, never from the points.
- In a wrapping flex strip an icon that is a sibling of the text drops onto its own line at 320 px and the UX check stays green: put the icon inside the text's span.
- Compare a live row's height idle and busy with a 27-character label (a `:has()` margin moved the row when a figure arrived), and a bar button's focus ring against the window's top edge.
- Measure how much of the content below stays in sight with this node's real names before setting a column's width; a name with its external-link icon wraps sooner than the name alone.
- Review a history chart with a record a few hours old at its longest range, and with two marks a few pixels apart: an even stub series hides both.
- A wide row in a table that may scroll at 320 px and 200 % text needs its content held to `100cqi` and `position: sticky`, or its words are cut.
- The UX stub keeps every `/__set` value until it is changed: a fresh stub, or every key set, for each picture.
- Check a container query's threshold against the real tile width at 1280 px.
