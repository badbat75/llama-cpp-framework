# Brief 93: "Used by" on the model profile page (user, 2026-12-16)

Criteria are numbered **93.n**; test names cite them so (`93.3`). No em-dashes. Edit no code here; the tester and
coder work from this. Column order is the user's ruling of 2026-12-16: "Configuration", then "Instance profile".

User request (Italian, 2026-12-16): on the model profile page, put "Used by" in place of the sentence "Context,
GPUs, layers, batch and cache are set for each configuration of this model, in the instance profile that holds
it:", with the list under it, perhaps as a table.

## 0. What exists

`ModelProfilePage.tsx` (~1125 to 1140, ~2395 to 2470) draws, under the h1 and the summary line:

1. `dl.assets` whose first row is "Used by" (`model-profiles-column-used-by`) fed by `doc.usedBy` (instance
   profile links, comma separated, or `model-profiles-unused` "No instance profile"), then the Origin row (brief 48);
2. one `p.intro` (`model-profile-placement-elsewhere`) and a `ul` of `model-profile-shadows-item` "{0} as {1}"
   fed by `doc.shadows` (`[{profile, profileName, id, name}]`), or, with none, `p.intro`
   `model-profile-placement-none` with a link to `#/profiles/instance`.

The same fact twice, from two fields, and the first said "No instance profile" for a model that had
configurations (the `Client::used_by` bug, being fixed in `pai-core`; after it `usedBy` lists the instance
profiles that hold a configuration). The model profile LIST page's "Used by" column (`usedBy`) is not touched.
`pai-config` (the GUI) has no instance profiles or configurations: the web is first, as for briefs 88 to 91.

## 1. Decisions (the designer's)

- **One section, one source.** A section "Used by" (visible `h2`) replaces both the head row and the note. It is
  fed by `shadows` alone: it names every configuration, which `usedBy` (profiles only) cannot. The head row
  "Used by" in `dl.assets` **goes** (it would say the same thing less well). `dl.assets` stays for the Origin row
  and is not drawn when there is no origin (an empty `dl` is not drawn).
- **Table, not list.** Two facts per item (the configuration, where it lives), several items: a table. Columns in
  the user's order, **Configuration | Instance profile**. One row per configuration; two configurations of one
  instance profile are two rows (no row spans: 1.3.1 and simpler for a screen reader).
- **Both cells are links.** Configuration, to the entry page `instanceProfileModelHref(profile, id)` (it was
  plain monospace text before: now it is a step closer, the user can reach the settings that the old sentence
  only mentioned); Instance profile, to `instanceProfileHref(profile)`. From here a user reaches the minus that
  removes a configuration (which unblocks Delete) in two clicks.
- **The per-configuration sentence stays, shorter**, as the section's first line: it tells why this page has no
  context, GPU or batch fields and where they are.
- **Delete's reason** keeps its meaning; only "listed above" becomes "listed under Used by" (93.9).
- Out of scope: any bff or manager change; the model profile list page; a Remove action on the rows; the
  instance profile page.

## 2. Criteria

### The section

**93.1 Where and what.** After the summary line and `dl.assets` (when drawn), before the settings `section`:
`<section aria-labelledby="model-profile-used-by-title">` holding `h2#model-profile-used-by-title` with the
existing key `model-profiles-column-used-by` ("Used by", reused), then, by case (93.2 to 93.4), the rest. The
heading outline stays h1, h2 "Used by", the visually hidden h2 "Settings" (1.3.1, 2.4.6:
https://www.w3.org/WAI/WCAG22/Understanding/headings-and-labels). The old head row and its `model-profiles-unused`
use on this page are gone (the key stays: the list page uses it).

**93.2 With configurations (`shadows` not empty).** In order: `p.intro` with new key
`model-profile-used-by-intro` "Context, GPUs, layers, batch and cache are set in each configuration, not on this
page."; then `table.used-by` (no `.table-scroll`: two short columns, it folds at 640, 93.6) with a `thead` of
two `th scope="col"`: `instance-profile-models-column-name` "Configuration" (existing key) and new
`model-profile-used-by-column-profile` "Instance profile"; a `tbody` with one `tr` per entry of `shadows`, in the
reply's order. The table is named by the heading (`aria-labelledby="model-profile-used-by-title"`), no caption
(1.3.1: https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships).
Cell 1: `a` to `instanceProfileModelHref(one.profile, one.id)`, text `one.name`, class `mono`. Cell 2: `a` to
`instanceProfileHref(one.profile)`, text `one.profileName`, else `names.nameOf('instance', one.profile)`, else
`name-unread` (the order the old list used). Link purpose is in the link text and the row (2.4.4:
https://www.w3.org/WAI/WCAG22/Understanding/link-purpose-in-context); no hidden text.

**93.3 No configuration (`shadows` empty or absent, an older bff).** The section holds only `p.intro` with the
existing key `model-profile-placement-none`, unchanged ("No instance profile serves this model yet: add it to
one in {0}, which asks the name clients select. Until then it is only a template."), `{0}` the link to
`#/profiles/instance` with text `nav-instance-profiles` (85.4, 88.22 as today). No table, no intro line, no
empty table. The `h2` still shows, so the user sees "Used by" with its answer.

**93.4 Loading and unread states.** There is no loading state of its own: the section is part of the document
read, so the page's own loading and not-found states (a model profile that did not load) draw no section. While
`doc.name` is null (names unread, `names-failed`) the section still draws from the reply: the configuration name
is the reply's `name`, never from the names store, and an unread instance profile name shows `name-unread`
as the link text (the one case; the link still works). A reply that read again after a Delete refusal (88.23)
redraws the section with the new rows; the table is not an alert and takes no live region (4.1.3 does not apply:
a result of the user's own refused action is already said by the refusal line).

**93.5 Keyboard, focus order and screen reader.** Tab order: the h1's controls as today, `dl.assets` links, then
each row's two links left to right, top to bottom, then the settings. Nothing in the section is a Tab stop but
its links (2.1.1, 2.4.3). A table reader hears "table, Used by, 2 columns, N rows", then each cell with its
header (1.3.1). Links show the focus ring of 5.1 (2.4.7, 2.4.13 as the sheet does).

### 320 px

**93.6 The fold at 639.98px (as brief 90.12).** Below 640 px the Instance profile column (`th` and `td`
`:nth-child(2)`) is hidden (`display: none`, so out of the Tab order and the accessibility tree) and the first
cell holds, after the configuration link, a muted `span.used-by-inline` (`display: block`) with new key
`model-profile-used-by-inline` "Instance profile: {0}", `{0}` the same link (split the text on its placeholder as
brief 90.12 does for "Model: {0}"). From 640 px `.used-by-inline` is `display: none` and the column shows.
Reading order is the same in both layouts (configuration, instance profile). Both cells take
`overflow-wrap: anywhere` and `.used-by-inline` too, so a 32 character name cannot widen the table at 320 px or
at 200 % text (1.4.10: https://www.w3.org/WAI/WCAG22/Understanding/reflow). The media rule sits AFTER the
base rule it overrides (playbook pitfall: same specificity, later wins); the rows take the same cell padding as
`.instance-profile-models` at 320. The media query is in `px`, not `em`, like 90.12.

**93.7 Measurements (UX check).** At 1280 and 320 px, light and dark, 200 % text: no sideways scroll; at 1280 px
the table's width is its content's or the page's (no stretch past the text column of the page), the two columns'
text tops align per row; at 320 px a row is the link, then the muted line, nothing cut mid-word; the h2 sits
`--space-3` above the intro and the intro above the table as other sections do. Look at the screenshots too.

### Wording and the rest of the page

**93.8 Strings.** New: `model-profile-used-by-intro`, `model-profile-used-by-column-profile`,
`model-profile-used-by-inline` (texts above, 93.2 and 93.6). Changed text: `model-profile-delete-blocked`
(93.9). Retired (remove from `en_US.json`, nothing else uses them): `model-profile-placement-elsewhere`,
`model-profile-shadows-item`. Kept: `model-profile-placement-none`, `model-profiles-column-used-by`,
`model-profiles-unused` (the list page), `instance-profile-models-column-name`, `name-unread`.

**93.9 The Delete's reason (briefs 88.23, 92.10).** `usedBy`/`shadows` still decide `canDelete` as now
(`shadows.length > 0 || modelProfileInUse(doc.usedBy)`): after the `pai-core` fix the two agree, and the guard
for an old reply stays, no code change. The reason's words, shown as the tip on the button (brief 92) and as the
hidden description, become new text of `model-profile-delete-blocked`: "Cannot be deleted while it has
configurations: remove each from its instance profile first, as listed under Used by." (The tip is far from the
table, so the words name where to look; 3.3.1 spirit: say what to do and where.) `model-profiles-delete-in-use`
(the list's trash can) and `api-model-profile-assigned` are unchanged.

**93.10 Accessibility floor.** Contrast of the link and the muted line by the existing tokens (1.4.3); the link
is not colour alone (underline as the sheet's links, 1.4.1); each row's two links are 24 px or more tall
(2.5.8: https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum) like the instance profile table's.

## 3. Tests to amend and add (the tester; grep before editing)

- `fe/src/ModelProfilePageIP5.test.tsx` ~229 (the head row's `model-profiles-unused`), ~360 to 392 (the
  `p.intro` and `ul` of the note: now `p.intro` `model-profile-used-by-intro` and the table's two link columns),
  ~436 (the blocked text, now 93.9).
- `fe/src/Shadows88cModel.test.tsx` ~150 to 190: `model-profile-shadows-item` pins and the `ul` become table
  rows (cell texts, hrefs, row order); the none case (`model-profile-placement-none`) stays as is; the "not a list
  when no Shadow" test becomes "no table when none".
- `fe/src/Shadows88c.test.tsx` ~296 to 312: the strings table: drop the two retired keys, add the three new, the
  new delete-blocked words.
- `fe/src/NamesPagesV2b.test.tsx` ~400 to 412 (queries the note then its next sibling `ul`) and
  `fe/src/InstanceProfileTable90b.test.tsx` ~370 to 390 (the words table of 90.14: the intro and delete-blocked
  texts).
- `fe/src/Reflow.test.ts` / the `Reflow87a` style CSS tests: add the class names `used-by`, `used-by-inline` and
  the 639.98 rule (as 90.12's pins).
- `fe/ux/check.js` state `model-profile-shadows` (~1798): `p.intro + ul > li` becomes
  `table.used-by tbody tr >> nth=1`; the wait on the Delete's line is the Delete's tip text (brief 92 already
  moved it), `model-profile-shadows-none` waits on the same `p.intro` as now; add a 320 px state with the table
  (fold, probe scrollWidth vs clientWidth, as 86c asks) and a 200 % one. The stub's `shadows=two` serves two
  configurations of two instance profiles; one of its rows should repeat an instance profile (it does:
  `Coder` twice).
- New test names: `93.1` (outline), `93.2` (columns, order Configuration then Instance profile, links and hrefs,
  `name-unread` fallback), `93.3` (none, no table), `93.4` (names unread), `93.6` (the inline line's text and the
  CSS rule), `93.8` (strings), `93.9` (delete reason).

## 4. For the user

1. Should Delete's reason say more than "as listed under Used by", e.g. a link to the section? Not proposed (a
   tip holds no link: 1.4.13 hoverable content costs more than it earns).
2. A "Remove" on each row (a minus, as the instance profile table has) would free Delete without leaving the
   page; not in this brief (it would write to the instance profile from the model's page: the user's call).
