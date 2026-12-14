# Brief 82: the Add form names the listed model profiles, with a hide flag (slice S20a)

Criteria are numbered **82.n**; test names cite them so (`82.2`). One slice, 12 criteria. The web slice of
`PLAN.md` step 20: the add form offers only the pool's model profiles the profile does not list yet, so a
listed model is a silent omission: the user met it 2026-12-14 ("non offre qwen4": profile `llm` `8af019de`
lists Qwen4-35B-A3B-Q8_0 `1ffa699d`, the form offered nothing for it and no hint where its settings live).
The form now names every listed model it can name and links each to its entry row, where the settings are
changed and saved, and carries the user's flag of 2026-12-14 ("al massimo un flag nascondi model profile già
in uso") to hide those names on request. The user placed the flag in both the Add form and the
create-from-source form; that form is step 20 S20b (the architect designs it), brief 82 covers the Add form
only. The one-entry-per-model rule, the unnamed drop (28 V2b.3), the names-failed line, the copy sources and
Start from picker (brief 81) and the empty-pool path stay as they are; no new verbs, routes or strings beyond
the two of section 3. No em-dashes anywhere.

## 0. What exists

- The add form, `fe/src/InstanceProfilePage.tsx`: `left` (963 to 968: pool ids minus listed minus unnamed,
  28 V2b.3), `unnamedLeft` (970 to 976), `pickerUnread` (977), `nameOfModel` (978; `refName` 332 to 335:
  `''` while names are unread, the name else `name-unread`), `openAdd` / `resetAdd` (1000 to 1019: each
  opening resets the choice and the words). The markup (1355 to 1500): `h3`, status `p`, `NamesFailed`, then
  the pool branches: `LoadingText` (1377), failure with Sign in (1378 to 1391), add-none (1392 to 1403:
  `instance-profile-models-add-none` and a `nav-model-profiles` link to `#/profiles/model`; nothing at all
  when `unnamedLeft`), else the select (1406 to 1448), StartFromRadios and CopyField (1454 to 1480),
  `.save-actions` (1483 on).
- The table above links each row to its entry: `instanceProfileModelHref(profile, id)` =
  `#/profiles/instance/<p>/models/<m>` (`fe/src/route.ts` 134 to 136). The reads:
  `GET /api/profiles/instance/{p}` answers `models: [{id, keys}]` in file order
  (`fe/briefs/api-contract.md` 1052); `GET /api/profiles/model` the pool's ids in file order. The checkbox
  to reuse: `Check` (`fe/src/Field.tsx` 365 to 397), `label.check` holding `input[type="checkbox"]` and its
  visible text.
- Pinned: 26.8's add-none test (`fe/src/InstanceProfiles2.test.tsx` 1007). The UX stub: `office` lists
  nothing, `default` and `coder` list entries (`fe/ux/stub.py` 671 to 675); the pool's three models are all
  named (707 to 709, 1803 to 1820).

## 1. The design

### 1.1 The flag and the block, after the Model profile field

When the form can name at least one listed model, it shows, below the Model profile field (above Start from
and the buttons): the flag, then the block. The flag is `Check` reused unchanged: id `${fieldId}-add-hide`,
visible text `Hide listed model profiles` (section 3). The block is a `p` with the lead of section 3, then a
plain `ul` with one `li > a` per listed model. No new component, class or token; the `ul` keeps the browser's
list markers, so its list semantics survive in every engine. The block is reference, not a control: not
inside a `.field`, so the `.field-control` wrapping rules do not apply.

- **Default and rule:** unchecked, so the form explains: the user who meets "qwen4 not offered" reads why
  (it is listed) and where its row is (user, 2026-12-14: the default must explain, never hide silently).
  Checking the flag drops the block from the DOM and the form is exactly what it is today.
- **Only when the block renders** (a named listed model, pool in a data branch): nothing to hide, no chrome
  (principle 4). **No persistence:** `resetAdd` puts it back to unchecked at each opening and close, with
  the choice; a remembered hiding preference is a setting, outside "at most a flag". Toggling sends nothing
  and moves no focus.

Worked example (the real node): on `#/profiles/instance/8af019de` the `+` opens the form; the select offers
the pool's unlisted named models, qwen4 is not among them (listed); below the select the flag, the lead, then
the link `Qwen4-35B-A3B-Q8_0` to `#/profiles/instance/8af019de/models/1ffa699d`. Checking the flag drops the
block; if qwen4 were the pool's only model, the unchecked form shows the add-none text, the Models link, the
flag and the same link.

### 1.2 The rows: names, the read's order, the entry row's link

A row is a listed model the names store names (`nameOf('model', id) !== null`), in the page read's order
(`models`, the table's order); the link's text is that name, never the id (28), its `href` is
`instanceProfileModelHref(profile, id)`, the table's own helper. A listed model the names store cannot name
is not in the block (28 V2b.3: names, never ids), even though the table shows it as `name-unread`: the block
names, the table is unchanged. While the names read is unread there is no row and no lead: the block and the
flag render nothing (no empty chrome, principle 4).

### 1.3 The empty-`left` case and the unnamed drop

- `left` empty, not `unnamedLeft`: the add-none text and Models link stay exactly as today (26.8); the flag
  and the block render below them, unchecked by default. The two agree: the text states the state and points
  to creating more, the block names the listed ones and points to their entries. The lead after it repeats
  "listed" in substance; accepted over a second DOM shape (a question for the user).
- `left` empty, `unnamedLeft`: today the form shows nothing but the names-failed line above; the flag and the
  block render below it when named listed models exist, ending the silence about the listed ones. The
  names-failed line and its `pickerUnread` logic are unchanged; the unnamed drop from the select, the copy
  sources and the buttons are untouched.

### 1.4 Screen reader and sign-in

After the select the form reads: the checkbox named by its visible label, the lead paragraph, then "list, N
items", each a link named by its visible model name (the visible words are the whole name, so no hidden
phrase is needed, [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name); the list is announced as a list,
[1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). The checkbox is native, so Space toggles it
and its state change is the announcement; the content it drops is the user's own adjacent change, no status
message is injected ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages) does not apply). No sign-in
surface for flag or block: the page is administrator-only, and a session lost while the form is open takes
the section's existing handling (the reads fail, the pool branch shows its Sign in button), the flag and
block following the data: no names, neither.

## 2. States

| State | What shows |
|---|---|
| pool loading or failed | today's form (LoadingText, or the failure with Sign in); no block, no flag |
| named listed models exist, flag unchecked (default, every opening) | select branch: the select, the flag, the lead and the `ul`; empty-left: add-none text, Models link, flag, lead and `ul`; unnamedLeft: the names-failed line, flag, lead and `ul` |
| named listed models exist, flag checked | exactly today's form in each branch |
| no named listed models | today's form; no block, no flag |

## 3. Text (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `instance-profile-models-already` (new) | `Open a listed model to change its settings:` |
| `instance-profile-models-add-hide` (new) | `Hide listed model profiles` |

One sentence for the lead: the state (listed) and the action (open, to change settings), following the
add-none text without repeating it. The flag's word is the UI's own "listed" (add-none: "already listed"),
the user's "già in uso" on this node. Reused unchanged: `instance-profile-models-add-none`,
`nav-model-profiles`. No em-dash.

## 4. Acceptance criteria

1. **82.1 The block's place and shape.** With a named listed model L and an unlisted named model U, the open
   form (flag unchecked) holds in this document order: the `h3`, the status `p`, `NamesFailed` when shown,
   the `.field` with the select (U offered), a `label.check` checkbox named `Hide listed model profiles`, a
   `p` with `instance-profile-models-already`, a `ul` with one `li > a` for L, then StartFromRadios and
   CopyField when pairs exist, then `.save-actions`. No new component, class or token.
2. **82.2 The rows.** The `ul` holds exactly the listed models the names store names, in the page read's
   order; each link's `href` is `instanceProfileModelHref(profile, id)`, its text the model's name, no id
   anywhere in the block; a listed model with no name is absent. The select's options are unchanged.
3. **82.3 The empty-`left` case.** With every pool model listed and named: the add-none text and the
   `nav-model-profiles` link to `#/profiles/model` as today (26.8's test unchanged), no select, the `+`
   stays, and the flag, the lead and the `ul` follow them.
4. **82.4 The pool unread.** Pool loading: `LoadingText` only; pool failed: the failure text with its Sign
   in button as today: in neither the block nor the flag renders.
5. **82.5 The unnamed drop.** An unlisted unnamed model stays out of the select and the names-failed line's
   logic (`pickerUnread`) is unchanged; a listed unnamed model stays out of the `ul`; while the names read
   is unread the block and the flag render nothing.
6. **82.6 The flag.** `Check` reused: `input[type="checkbox"]` id `${fieldId}-add-hide` inside a
   `label.check`, its visible text the label's name
   ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
   [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); it renders only when the block renders,
   unchecked on every opening (`resetAdd`), enabled while an add runs (it sends nothing).
7. **82.7 The flag hides and shows.** Checked: the lead and the `ul` are absent from the DOM in all three
   branches and the form is exactly today's; unchecked: the block returns in the same place. No focus moves
   on either switch, no read or write is sent.
8. **82.8 No new reads, no focus, no sign-in surface.** Opening the form sends the requests of today (the
   copy-sources read of 81.2 and the page's reads) and nothing more; the block and flag render from the
   existing state; opening moves no focus beyond today's; no Sign in control of their own.
9. **82.9 Strings.** The two keys of section 3 exist with those texts and no em-dash;
   `fe/src/test/bff.ts` copies them; no added key is unused.
10. **82.10 Accessibility.** The lead precedes the `ul` and the list is announced as a list with its item
    count ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); each link's accessible name is
    its visible model name ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)); the tab order is the
    select, the flag, the block's links, the radios, Add, Cancel
    ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)); Space toggles the flag and the links are
    keyboard-operable ([2.1.1](https://www.w3.org/TR/WCAG22/#keyboard)).
11. **82.11 Responsive.** At 320 px the flag's label wraps within its `label.check` and a long model name
    wraps inside its `li`, no sideways scroll, the same at 320 px with 200 % text
    ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
    [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)); the review measures the flag and block at 1280 and
    320 px in the three engines.
12. **82.12 The UX check and the old tests.** The state of section 5 passes in Chromium, Firefox and WebKit
    at 1280 and 320 px, light and dark, axe clean, no sideways scroll; `instance-profile-add` and
    `instance-profile-add-copy` pass unchanged (office lists nothing: no flag, no block);
    `fe/src/InstanceProfiles2.test.tsx` (26.8) and `fe/src/NamesPagesV2b2.test.tsx` pass unchanged.

## 5. UX check (`fe/ux/check.js`)

One new state after `instance-profile-add-copy`, no stub change (the stub's `default` lists Qwen3-27B and
the pool's other two are named):

- `instance-profile-add-listed`: `session=admin`, `#/profiles/instance/default`; expects the page heading and
  the `+`; opens: click `IP_ADD`, then `main form select` (still the form's first select; the flag adds no
  radio or select, so the 81 states' indices hold). The check reads the state, flag, lead and list included,
  at 1280 and 320 px, light and dark, as every state. The checked (hidden) rendering is today's form, pinned
  by the existing states and 82.7.

## 6. Out of scope

The create-from-source form's flag (step 20 S20b, the architect's design); persistence of the flag; the
add-none text and the Models link (26.8, unchanged); the unnamed drop and the names-failed line
(28 V2b.3); the copy sources and Start from (brief 81); the one-entry-per-model rule; any new verb or
route; the entry page itself; the block on any other form.

## 7. Tests that change

New: `fe/src/InstanceProfiles82.test.tsx` (the 12 criteria; the pool, the page read and the names through
`fe/src/test/bff.ts`). Changed: `fe/src/test/bff.ts` (the two strings' copies). Unchanged and required
green: `fe/src/InstanceProfiles2.test.tsx`, `fe/src/NamesPagesV2b2.test.tsx`, `fe/src/strings.test.ts`,
`fe/ux/check.js` beyond the one new state.

## Questions for the user (overnight defaults, to confirm)

1. The flag's label, "Hide listed model profiles", over "Hide model profiles already listed": the UI's own
   word is "listed" (add-none: "already listed"); the user's "già in uso" names the same thing here.
2. No persistence: the flag resets to unchecked at each opening (`resetAdd`); a remembered hiding preference
   is a setting, outside "at most a flag".
3. `fe/DESIGN.md` needs no line: the block and the flag reuse the plain list, link and `Check` patterns, no
   new token, component or state.

## Coordinator rulings (2026-12-14)

1. The label is `Hide listed model profiles`, as section 3.
2. No persistence, as 1.1.
3. No line in `fe/DESIGN.md`, as question 3 states.