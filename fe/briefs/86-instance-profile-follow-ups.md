# Brief 86: the instance profile page's four follow-ups (PLAN.md step 29)

Criteria are numbered **86.n**; test names cite them so (`86.9`). No em-dashes anywhere. The user
ordered these four on 2026-12-15 ("complete them now"); they are the designer's review of step 28
(brief 85). Five sub-slices, each in its own run, in this order: **86a** (Rust, the bff), **86b**
(the Placement column), **86c** (the Duplicate's unlisted alert and the arrival notice), **86d** (the
Common card), **86e** (copy another entry's settings). 86b needs 86a; 86c, 86d and 86e need nothing
from each other, and 86e reads 86d's card only through the focus rule 86.37.

## 0. What exists, verified

- `GET /api/profiles/instance/{p}` answers `{id, server, models, usedBy, revision}` with
  `models: [{"id", "keys"}]`, `keys` the COUNT of the entry's keys
  (`crates/bff/src/instance_pool.rs` 291-330, the row built at 316-319 from `entry.keys.len()`;
  README 1799; `fe/briefs/api-contract.md` 112). The page reads `keys` only (`fe/src/InstanceProfilePage.tsx`
  72-74, 272-275). **No values reach the page**: (a) cannot show "ctx 32768 · CUDA0, ROCm0" from this
  reply.
- `GET /api/profiles/instance` (the list) carries `models` as an array of ids only (233-262): not
  used here, left as it is.
- `GET /api/profiles/instance/{p}/models/{m}` answers `{profile, server, model, values, revision}`,
  `values` the entry's keys as the file holds them, name keys left out via
  `pai_core::profile_ids::is_name_key` (336-380; api-contract 1046). The page already reads it
  (`readEntry`, `fe/src/InstanceProfileModelEntry.tsx` 174-200).
- The entry's save is `PUT /api/profiles/instance/{p}/models/{m}` `{values, revision}`, the whole
  entry, a value a string or `null` for a cleared key, 409 `stale-revision` on a changed entry
  (791-900; api-contract 1047). The page's `reinit(values)` (`InstanceProfileModelEntry.tsx`
  1544-1556) rebuilds every derived state (draft, number boxes, GPU weights, tensor rows) from one
  values map, and `changed()` compares the draft with `loaded`.
- `pai-config` (the GUI) has no instance profile pool: the web is first (playbook), nothing to agree
  with.

### Decisions about the wire (the designer's)

1. **(a) needs one additive field, no new route.** The page's `models` rows gain `values`, the
   same map the entry route gives for that entry. The alternative, one `GET .../models/{m}` per
   row on arrival, is rejected: N reads for N rows, N partial failures to show, a table that
   fills in row by row. It is a **Rust slice (86a): tester and coder in Rust, no architect**: the bff
   reads the pool text it already reads, adds a field to an existing read reply, no route, trust
   boundary, identity or manager verb changes (ARCHITECTURE.md untouched; the architect is needed
   only if the coordinator reads "a field on a reply" as a protocol change).
2. **(c) needs no route.** The page reads the source entry with the existing `GET .../models/{m}`
   and puts its values in the form (the draft), saved through the existing `PUT`. The copy is
   **unsaved until Save changes**, so Discard undoes it: this is kinder than the add form's server-side
   copy and needs no revision handling. Sources are the OTHER ENTRIES OF THE SAME instance profile
   (the case the user has: the Duplicate's twins). Same profile means the same server profile, so no
   GPU of the source can be outside this entry's devices (`model-profile-device-outside`).
   Entries of other instance profiles: out of scope (question 1 at the end).
3. **(b) moves, never repeats.** A key is edited in exactly one place on the entry page. The Common
   card takes the rows out of the cards that hold them today; those cards keep their other rows.

## 86a. The bff: `values` on the page's model rows (Rust)

**86.1** `GET /api/profiles/instance/{p}`: each `models` row is `{"id", "keys", "values"}`, `values`
the entry's keys as `GET .../models/{m}` gives them (same filter, same order: file order, name keys
left out). A row with no keys has `"values": {}`.
**86.2** `keys` is unchanged (it keeps counting what it counts today) and `revision`, `usedBy`,
`server` and the order of `models` are unchanged.
**86.3** The list route `GET /api/profiles/instance` is unchanged (`models` stays an array of ids).
**86.4** The errors are unchanged (401 `session-required` first, 404 `no-instance-profile-named`,
the read failures).
**86.5** `crates/bff/README.md` (the route's line and the page row 1799) and
`fe/briefs/api-contract.md` 112 and the Instance profile section say it. The stub (`fe/ux/stub.py`)
serves the same field: each row's `values` is the dict its entry route already serves for that
entry.

## 86b. The Placement column shows its values (the Models table)

The column heads `instance-profile-models-column-placement` (value stays). The cell shows what the
entry decides most: the context, then the GPUs, then how many other settings it holds.

**86.6 The rule.** From a row's `values`, three parts in this order, each only when it exists:
1. context: `ctx-size`, the text as the file holds it: "ctx 32768";
2. GPUs: `device`, split on `,`, each id trimmed and kept as written, joined by ", ": "CUDA0, ROCm0"
   (the weights `tensor-split` are not shown);
3. the rest: the count of the entry's keys that are none of `ctx-size`, `device`, `tensor-split`:
   "2 more", "1 more"; no part when the count is 0.
The parts are joined by " · " (U+00B7 with a space each side; a glyph, not language, so it stays in
the code). Example: `ctx 32768 · CUDA0, ROCm0 · 2 more`. Only the context: `ctx 32768`. Only a
count: see 86.7.
**86.7 Fallbacks.** An entry with 0 keys: the muted `instance-profile-placement-default` as today.
An entry with keys but neither `ctx-size` nor `device`, or a reply with no `values` (an older bff
for a moment during an upgrade): the count in words as today (`instance-profile-placement-count`,
`-count-one`), so no cell is ever empty and no part reads "3 more" alone.
**86.8 Strings** (new, `fe/src/strings/en_US.json`):
- `instance-profile-placement-ctx`: "ctx {0}"
- `instance-profile-placement-more`: "{0} more"
- `instance-profile-placement-more-one`: "1 more"
The three old keys stay (`-default`, `-count`, `-count-one`).
**86.9 Screen reader (1.3.1, 1.1.1).** The " · " is `aria-hidden`; a visually hidden ", " (a
`.visually-hidden` span, the page's class) follows each part but the last, so the cell is read
"ctx 32768, CUDA0, ROCm0, 2 more". The parts are inline text, no list, no new role.
(1.3.1 Info and Relationships: https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)
**86.10 Layout.** The cell wraps (it is not `nowrap`); a long device list wraps at the ", " or
anywhere (`overflow-wrap: anywhere` on `.instance-profile-models td:nth-child(2)`, so a long id
cannot widen the table, CSS Text 3). The Duplicate and the minus stay one line in the last cell.
At 320 px the table keeps its box (UX R5, R7: the Placement column joins the mid-word rule's skip
for this cell only if the probe fails, name it in the report). The Placement cell is not a link:
the row's id link is the way in (unchanged).
**86.11 The tests' data.** Rows: no keys; `ctx-size` only; `device` of two ids with `tensor-split`
and `parallel` and `batch-size` (the example, "2 more"); `device` with one other key ("1 more");
three keys without ctx or device (falls to "3 settings"); a reply with no `values`.
**86.12 UX check.** State `instance-profile-placement` (`session=admin`, `#/profiles/instance/coder`):
expect the cell text of the first row built from the stub's values (`S[...]` with `?.replace`).

## 86c. The Duplicate's unlisted alert near its row, and the arrival notice first

**86.13 The alert is a row.** The unlisted alert (`instance-profile-duplicate-unlisted`, 85.10) moves
from below the table to a `<tr>` right after the SOURCE entry's row (where the Duplicate form was),
one `<td colSpan={3}>` holding the `<p role="alert">` with its link to the copy, exactly the text and
the `${fieldId}-copy-link` id of today. The row is in the table, so a screen reader reads it with the
table; the alert role announces it. (4.1.3 Status Messages:
https://www.w3.org/WAI/WCAG22/Understanding/status-messages)
**86.14 Sign-in.** The Sign in button of a 401 (`${fieldId}-copy-sign-in`) moves into the same cell,
after the alert's paragraph, with the same behaviour and the same focus return.
**86.15 Focus and life.** The focus goes to the alert's link as today (85.10). The alert leaves in
the same cases it leaves today (the next duplicate opened; the page's next read that replaces it).
A remove does NOT clear it (decision of the coordinator, 2026-12-15, after the reviewer's finding):
when the source row is no longer listed (removed, or gone after a read), the same alert shows right
after the table, before the add button, never in both places. Only one such alert exists. The section's own alert (`p role="alert"` after the status line) is unchanged for the
other refusals.
**86.16 Arrival: first, as a notice.** `instance-profile-duplicated` leaves its place after the
split paragraph and becomes the FIRST thing in the entry page's content, before `Summary`: a
`div role="status"` that is always mounted (empty), and when filled holds one `.notice` paragraph
(the `info` icon, `fe/DESIGN.md` Notice, no role of its own) with the text. An empty slot has no box,
margin or border. It is filled once, after the page has rendered, as 85.11 (4.1.3); a reload, Back or
any other arrival shows nothing.
**86.17 The source is a link.** In the sentence, `{0}` (the copy) is plain text and `{1}` (the
source) is a link to the source's entry page `instanceProfileModelHref(profile, <source model id>)`,
text the source's name sent. `announceCopy(hash, copy, source)` (`fe/src/ModelDuplicate.tsx` 55-62)
gains the source's model id, and `takeCopyArrival` returns it; the copy's name stays the sentence's
`{0}`. The sentence is split on its placeholders, `{1}` occurring twice in the text: both are the
link. (2.4.4 Link Purpose (In Context):
https://www.w3.org/WAI/WCAG22/Understanding/link-purpose-in-context)
**86.18 Strings.** `instance-profile-duplicated` keeps its text; none new.
**86.19 320 px.** The notice wraps inside the 16 px gutters; the alert row's text wraps; no sideways
scroll (1.4.10).
**86.20 UX check.** `instance-profile-duplicate-unlisted` now expects the alert inside
`table.instance-profile-models tr td[colspan="3"] [role="alert"]`; `instance-profile-duplicate-done`
expects the notice before the `Summary` text and its source link.

## 86d. The Common card

**86.21 What it holds, moved not repeated.** On the entry page only, a card `common`, FIRST (before
GPU distribution), title `instance-profile-entry-common-card`: "Common". Its rows, in this order, taken
out of the cards that hold them today with their labels, hints, enable rules and controls unchanged:
1. `ctx-size` (Resource / context), 2. `parallel` (Resource / context), 3. `batch-size`, 4.
`ubatch-size` (Resource / context), 5. `cache-type-k`, 6. `cache-type-v` (KV cache), 7. the GPUs
fieldset (`device` with `tensor-split`, the row `kind: 'gpu'` of GPU distribution), 8. `n-gpu-layers`
(Hardware). Order reason: what the Placement column shows first (context) first, then what is
asked most. No key is in two cards: the cards they left show their remaining rows
(GPU distribution: the model file's facts line and Split mode; Hardware, Resource / context and
KV cache: the rest); a card left with no field is not drawn (`entryCards()` already drops it).
**86.22 Strings** (new): `instance-profile-entry-common-card`: "Common"; and the intro (the card's
`introLines`, one paragraph) `instance-profile-entry-common-intro`: "What is changed most often for one
entry: its context, parallel requests, batch sizes, cache types and GPUs. Everything else is in the
cards below." No About. (2.4.6 Headings and Labels:
https://www.w3.org/WAI/WCAG22/Understanding/headings-and-labels)
**86.22b Where the GPU sentences go (amends 86.21/86.22).** Nothing about the GPUs stays in the GPU
card that is not about what it keeps (the model file's facts line and Split mode):
1. The sentence naming the server profile, `instance-profile-entry-devices-of` ("The devices of the
server profile {0}.", unchanged), is the HINT of row 7, the GPUs fieldset, inside Common: shown under
the fieldset's legend and named by its `aria-describedby`, like every row's hint (1.3.1
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships). It is no longer joined to any intro.
2. The GPU distribution card's intro is the key `instance-profile-entry-gpu-intro`, same key, new text:
"How this model is split across the GPUs. Which GPUs, and how much each holds, are set in Common."
Alone, one paragraph; `EntryCards.tsx` no longer rewrites `introLines` for `gpu` (the `devicesOf` prop
goes to the Common card's GPU row only).
3. The card About `model-profile-gpu-distribution-about` stays on the GPU distribution card (it also
explains Split mode layer and the ratios), text unchanged, shared with the model profile page; no
About is added to Common. Its words on checkboxes and Move up/Move down are read from the GPU row in
Common: the intro above says so (2.4.6).
Tests: InstanceProfiles3.test.tsx ~710-721 (R12): the GPU card intro is now exactly
`words('instance-profile-entry-gpu-intro')`, still no `models.ini`; ~742-745: the devices-of text is
found in the Common card (`card(main,'instance-profile-entry-common-card')` area), not the GPU card, and
the GPUs fieldset has it in its `aria-describedby`; ~768-784: the About button and panel are still in
the GPU distribution card, unchanged; NamesPagesV2b2.test.tsx ~469: find
`en('instance-profile-entry-devices-of', SERVER_NAME)` alone (it is its own element now), and the GPU
intro text separately; still no server profile id on the page. Strings: the value of
`instance-profile-entry-gpu-intro` changes, no key is added or removed.
**86.23 How, kept small.** The card is made in `EntryCards.tsx` (`entryCards()`): the entry page's
list is built from the `CARDS` rows by key and a Common card is put in front, the rows removed from
the others by the same filter. The model profile page's cards (`CARDS`, `pageCards`) are NOT changed:
it still holds all of them, the two pages stay "one card set" except for this one card, which
`fe/DESIGN.md` 5.2 now says.
**86.24 Everything that follows the key follows the card.** `cardOf(key)` gives `common` for the eight
keys, so `reveal(key)` (23 K.6) opens Common for a refusal, a clash (41) and a mark; the jump list's
first button is "Common" (`cardJumps()`); the card folds, is open on a first arrival and its fold is
remembered (`useCardMemory('instance-profile-entry', cardIds(), [])`; a remembered layout from before
has no `common`, which opens). The jump list's order and the tab order follow the card order.
**86.25 Unchanged.** Every save, error, mark, clash, "changed" mark, GPU weight/rows behaviour and
`aria-describedby` of the eight rows. Only their card changes, so every test that finds a field by
label or id still finds it; tests that count cards or list the jump buttons are updated (name them
in the report: the ones citing `cardIds`, `H10.10`, `23 K.5`, `196`).
**86.26 Composition at 1280 and 320.** The Common card has the page's card width; the GPUs fieldset
keeps its two-column placement as in GPU distribution (playbook pitfall: measure the children's x at
1280). At 320 the card's fields are one column as every card's.
**86.27 UX check.** The state `instance-profile-entry` expects the heading "Common" first among the
`h3`; a state `instance-profile-entry-common` (on `coder`'s first entry) expects `#...-ctx-size`
inside the Common card.

## 86e. Copy another entry's settings onto this entry

**86.28 Availability.** The entry page's content reads `GET /api/profiles/instance/{p}` once on
arrival (in the batch `readAll` makes, so the form is drawn once, with it) for the profile's entries.
When it lists another entry besides this one, the control below is drawn. With no other entry, or
when that read fails, the control is not drawn and nothing is said (it is an optional shortcut; the
page works without it). It is also not drawn on a missing entry.
**86.29 The button.** Under the split paragraph and before the jump list: a secondary button with the
`copy` icon and `instance-profile-entry-copy-open`: "Copy settings from another entry",
`aria-expanded`, `aria-controls` the panel. Reuse the add button's class; height `--control-h`.
**86.30 The panel, in place** (a Confirm in place, `fe/DESIGN.md` 5.2: the panel IS the confirm, no
second dialog), opened under the button, labelled by an `h3` carrying the button's text:
- a native `select` labelled `instance-profile-entry-copy-from`: "Copy from", one option per OTHER
  entry of the profile, in the file's order, text the model's name (`name-unread` for one with no
  name), the first selected;
- the note `instance-profile-entry-copy-note`: "Replaces this entry's context, GPUs, layers, batch and
  cache in the form with those of the entry you choose, and clears the ones it does not set. Nothing is
  saved until you press Save changes." (`aria-describedby` of the select);
- when the form has unsaved edits, one more sentence in the note,
  `instance-profile-entry-copy-dirty`: "Your unsaved edits on this page are replaced too.";
- buttons: primary `instance-profile-entry-copy-button`: "Replace settings", then `create-cancel`;
- a `role="status"` line for the panel.
On open the focus goes to the select. Cancel, and the Escape key inside the panel, close it and return
the focus to the button. (2.4.3 Focus Order: https://www.w3.org/WAI/WCAG22/Understanding/focus-order;
3.3.2 Labels or Instructions: https://www.w3.org/WAI/WCAG22/Understanding/labels-or-instructions)
**86.31 Replace.** The press reads `GET /api/profiles/instance/{p}/models/<chosen>` (the source's
`values`), the status says `instance-profile-entry-copy-reading`: "Reading {0}…" (`{0}` the source's
name), the buttons are `aria-disabled`, a second press sends nothing. On 200 the form takes the
source's `values` whole, `reinit(values)` (every key the source lacks is cleared, so Save sends it as
`null`), `loaded` and the revision stay, so `changed()` shows exactly what differs and the Save bar
turns to "You have unsaved changes". The panel closes, the focus returns to the button, and its
live line (the page's own `role="status"`, announced) says `instance-profile-entry-copy-done`:
"Settings of {0} are in the form. Save changes to keep them, or Discard to go back." `{0}` the source's
name. The restart offer and the saved states answer it as any edit does (`offer.edited()`).
(4.1.3)
**86.32 Refusals** (the panel stays open, the status line carries the words, the focus stays on
Replace):
- 404 (the source entry is gone): `api-no-instance-profile-model` with the source's name, and the profile's
  entries are read again, the select losing the option;
- 401 `session-required`: `session-ended-retry` with the page's Sign in (the bar's sign-in dialog),
  after which the focus returns to Replace; 403 `session-not-administrator`: `session-revoked`;
- 503, 504 and any other: `api-other` with the key, or `request-failed` with no reply.
**86.33 What is not touched.** The model profile, the server profile, the entry's name and the saved
file: nothing is written until Save changes. The copy brings `n-gpu-layers` and the GPUs as the
source holds them (same server profile, so the devices exist); a different model's layer count
is the user's to check, which the note says in plain words ("whatever the model").
**86.34 Keyboard and screen reader.** Tab order: split paragraph links, the button, (open: the select,
Replace, Cancel), the jump list. The select is a native one (the playbook: a closed select fires
`change` on arrow keys, harmless here since nothing is written on change). The panel's heading
and the note are read with the select.
**86.35 320 px.** The select takes the panel's width, the two buttons wrap under it; the panel has the
16 px gutters; no sideways scroll.
**86.36 UX check.** State `instance-profile-entry-copy` on `coder`'s first entry: click the button,
wait the note's text, press Replace, wait the done line; and
`instance-profile-entry-copy-gone` with a stub value that makes the source's entry read answer 404
(wait the `api-no-instance-profile-model` words). Stub: the entry route already serves the values.
**86.37 Focus into the Common card.** After Replace nothing is revealed (the focus is on the button);
when the user then saves and a refusal marks a field, 86.24's `reveal` applies unchanged.

## Questions only the user can answer

1. Copy from entries of OTHER instance profiles too (86e takes this profile's only)? It needs a
   picker of every profile's entries and the check that the server profile's GPUs match; the add form
   already offers it (brief 81). Recommended: not now.
2. 86.6 shows `ctx-size` and `device` and counts the rest ("2 more"). Should `parallel` also show
   ("x2")? Recommended: not now, the count is enough and the cell stays short.

## Out of scope

Copy across instance profiles; showing the weights of `tensor-split`; sorting the table by a column;
a Duplicate on the entry page; any manager change; changing the model profile page's cards.
