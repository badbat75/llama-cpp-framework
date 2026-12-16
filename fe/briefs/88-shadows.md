# Brief 88: Shadows in the web UI (PLAN.md step 31, slice 4)

Criteria are numbered **88.n**; test names cite them so (`88.5`). No em-dashes anywhere. Contract:
`ARCHITECTURE.md` "Shadows: a model profile is a template, each instance profile entry is a Shadow
of it" (design, user 2026-12-15; not built when this brief was written). The user's rules of
2026-12-15, not to reopen: a model profile is a template that no instance serves; adding it to an
instance profile creates a **Shadow**; the name a client sees and selects is asked at that moment,
prefilled, and locked afterwards; the same model may be added any number of times; Shadows are not
in the model profile list; deleting an original is refused while a Shadow of it exists.

This brief REPLACES, in the places named below: brief 82 (the add form hides nothing, so its
listed-model handling goes), brief 84 (the "(listed)" mark and the 409 of `instance-profile-model-listed`
go, both its criteria 84.1 to 84.3), brief 85 part B (Duplicate becomes Add another Shadow, one write
instead of two; 85.4's `usedBy` note becomes `shadows`), brief 86's entry-page head, and the Notice row
of brief 87 for an unlisted copy (there is no unlisted copy any more). Briefs 83 (no Hide flag), 81
(start from another entry, now the add's `from`) and 87's Placement column stay.

## 0. What exists, and what the bff will answer

- Add form (`InstanceProfilePage.tsx`): a select of named model profiles with a "(listed)" suffix on
  listed ones, radios "llama.cpp's defaults" / "Another entry's settings" with a CopyField, the 409
  `instance-profile-model-listed` on the section's refusal line. Row actions: Duplicate (a form row
  that makes a model profile, then adds it: two writes, states 85.8 to 85.11 and the Notice row), minus.
- New wire (design, additive unless said): `POST /api/profiles/instance/{p}/models` body
  `{model, name, from?}` (`from` as today's `fromProfile`/`fromModel`: the coder keeps the existing
  field names the bff documents; the brief says "the source entry") answers 201 `{id, name}` plus the
  affected answer; a body without `name` is 400. The rows of `GET .../instance/{p}` and the entry page
  `GET .../{p}/models/{m}` gain `name` and `shadowOf: {id, name}`; `{m}` in every entry route is the
  **Shadow id** (8 hex, unique on the node). `GET /api/profiles/model/{id}` gains `shadows: [{profile,
  profileName, id, name}]`. `GET /api/profiles/instance` row `models` stays a list of original ids.
- Refusals of the add: 409 `profile-name-taken` (`field: "name"`), 422 `invalid-model-profile-id`
  (`field: "name"`, an empty name too), 404 or 422 `no-model-profile-named` (`field: "model"`), 422
  `no-instance-profile-model` (`field: "from"`), 404 `no-instance-profile-named`, 400
  `instance-profile-malformed`, 401 `session-required`, 403 `session-not-administrator`, 503
  `client-unavailable`, 504 `client-timeout` (outcome unknown), 502 `client-other`. Delete of an
  original: 409 `model-profile-assigned` (now judged on Shadows; its `args` name the instance
  profiles).
- The names store (`names.ts`) still names originals (`nameOf('model', id)`). A Shadow's name comes
  from its row or entry (`name`), never from the store; its original's name comes from `shadowOf.name`
  (fallback `nameOf('model', shadowOf.id)`, then `name-unread`).
- `pai-config`'s GUI has no Shadows and no instance profiles: the web is first, as for step 25.

## Decision (the designer's)

A Shadow is a **named row**, not a new page type. The instance profile page's Models section keeps
its table, its Placement column and its in-place forms; what changes is what a row says (the name the
client sees, plus "Shadow of <original>"), what Add asks (a name), and that nothing is ever "already
listed". The user wrote "name dialog"; the design guide's rule is forms in place, no dialogs
(`fe/DESIGN.md` 5.2), so the name is asked in the form that is already open (the add form, the
row's form), not in a modal. Splitting the work so the small coder keeps 10 criteria per slice:

- **88a** the instance profile page: shared rules, the add form, the rows, remove (88.1 to 88.11).
- **88b** Add another Shadow on a row (88.12 to 88.18).
- **88c** the entry page, the model profile page, retired strings, the UX check (88.19 to 88.30).

88a settles the shared rules (names, suggestion, errors); 88b and 88c read 88a's keys.

## Slice 88a: the add form and the rows

**88.1 The suggestion, one pure function.** `suggestShadowName(original: string, taken: string[])`
returns the first of `original`, `original_cp01`, `original_cp02`, ... (two digits, then `_cp100` and
on) whose lowercase is not among the lowercased `taken`. `taken` is the `name` of every row of THIS
instance profile (the page's record), nothing else: no other instance profile, no model profile name,
no names store. `original` is the model profile's name (`nameOfModel`); with the names store unread or
lacking it, the model's id. No other automatic suffix anywhere. A name that breaks the charset (a
model profile's label may hold spaces) is NOT cleaned: the user may overtype it, and the manager's 422
shows on the field (88.4). (Choice 1.)

**88.2 The add form asks the name.** After the select, in the same wrapping field row pattern as the
form's other fields, a text field: label `instance-profile-shadow-name` "Name clients select", hint
`instance-profile-shadow-name-hint` linked by `aria-describedby`, `autocomplete="off"`, `spellcheck`
off, monospace like ids. The field shows only once a model is chosen (the choose option is first and
leaves it hidden), and is prefilled by 88.1. Changing the select re-prefills **until the user has
typed in the field**; after that the typed text stays whatever the select does (a `dirty` flag; typing
the prefill back is typing). The select lists **every** named model profile in the pool's order, never
hides one, never marks one: no "(listed)", no `disabled`. (3.3.2 Labels or Instructions:
https://www.w3.org/WAI/WCAG22/Understanding/labels-or-instructions; 3.3.7 Redundant Entry is not at
stake: the hint says the name is locked.) After a successful add the form keeps its select on the model
just added and re-prefills (the next free name), so adding the same model again is one press; the focus
stays on Add. (Choice 2.)

**88.3 Locked name, said before it is made.** The hint reads: "Clients ask for the model by this name.
It cannot be changed later. Letters, digits, '.', '-' and '_'." (3.3.2.) The same sentence is on every
form that asks a name (88.12).

**88.4 The write and its refusals.** Add sends `POST .../instance/{p}/models` `{model, name: <trimmed>,
from?}`. A name empty after trimming sends nothing: `field-error-required` under the name field,
`aria-invalid`, focus on it (3.3.1 Error Identification:
https://www.w3.org/WAI/WCAG22/Understanding/error-identification). A model not chosen answers the
form's existing choose error. While sending the status line says the add's existing
`instance-profile-models-adding` wording if the page has it, else new `instance-profile-shadow-adding`
"Adding…", Add and every row control `aria-disabled` (the page's `busy`), a second press sends nothing.
Refusals, each under the control it names, `aria-invalid`, focus there, the form open and its values
kept, the record read again where the answer says the page was stale:
- 409 `profile-name-taken` (`field: "name"`): new `instance-profile-shadow-name-taken`: "This instance
  profile already serves a model as {0} (names are compared without letter case). Pick another name."
  `{0}` is the name sent. The stale-suggestion race lands here; the page never renames silently, and
  reads the rows again so the next prefill is right.
- 422 `invalid-model-profile-id` (`field: "name"`): the existing `api-invalid-model-profile-id` with
  the name sent.
- `no-model-profile-named` (`field: "model"`): `api-no-model-profile-named` on the select, the names
  and the pool read again.
- 422 `no-instance-profile-model` (`field: "from"`): the existing `api-no-instance-profile-model` with
  the source's name, on the copy field (as 81).
- 404 `no-instance-profile-named`, 400 `instance-profile-malformed`: as the page already maps them.
- 401: `session-ended-retry` with the sign-in link; 403: `session-revoked`.
- 503: `api-client-unavailable` as the page does; 504 and a 201 with no `id`: new
  `instance-profile-shadow-add-unknown`: "The manager did not answer in time, so the Shadow may or may
  not have been added. Read the list below." on the section's alert, the record read again.
- anything else: `api-other` with the key, or `request-failed` with no reply.

**88.5 Success.** 201 `{id, name}`: the record is read again, the row appears, and the status
(`role="status"`, mounted empty and filled after the render, 4.1.3 Status Messages:
https://www.w3.org/WAI/WCAG22/Understanding/status-messages) says `instance-profile-model-added`
with `{0}` the NAME sent (existing key, existing text "{0} added. It runs with llama.cpp's defaults
until you set its placement."); with a `from`, the existing `instance-profile-model-added-copied`
("{0} added from {1}.", `{1}` the source row's name). The page does not navigate (the user may add
several; the name is set, the hardware is the next, optional, step). (Choice 3: one click, stay.)

**88.6 The rows.** Each Shadow is one row of `table.instance-profile-models`: first cell, a link
whose text is the Shadow's `name` to the entry page `instanceProfileModelHref(p, <shadow id>)`, then
under it a muted line `instance-profile-shadow-of`: "Shadow of {0}" with `{0}` the original's name
(plain text, not a link: the link is to the entry page; the original's page is one click from there,
88.21). The row's id and ids built on it (`<row id>-minus`, the remove confirm) use the **Shadow id**.
Two rows of one original have different names and different ids; two rows never read alike (the name
is unique per profile, ignoring case). Order: the record's order. The Placement column and its 320 px
behaviour are brief 87's, unchanged, keyed by the Shadow's entry. (1.3.1 Info and Relationships:
https://www.w3.org/WAI/WCAG22/Understanding/info-and-relationships)

**88.7 The link's accessible name.** The visible name and the "Shadow of {0}" line are both inside the
first cell; the link's accessible name is its text, the name only (2.5.3 Label in Name:
https://www.w3.org/WAI/WCAG22/Understanding/label-in-name); the muted line is read by a screen reader
in the cell after the link, in reading order, and is not `aria-hidden`.

**88.8 Remove.** The minus is unchanged in place, 40 px, name from `instance-profile-models-remove-row`
whose text becomes "Remove {0} from this instance profile" with `{0}` the Shadow's name; its Confirm in
place (`ConfirmRow`) says `instance-profile-models-remove-question`, new text "Remove {0} from this
instance profile? Its settings here are removed and clients can no longer select it by that name. The
model profile stays." Removing the entry IS deleting the Shadow: no second step. Success status
`instance-profile-model-removed` "{0} removed." unchanged, `{0}` the Shadow's name. Focus after: the
existing rule (the next row's link, else the Add button).

**88.9 Empty and add-none.** The empty section keeps `instance-profile-models-empty` unchanged. The
add form's none state is now only an EMPTY POOL: `instance-profile-models-add-none` becomes "There is
no model profile to add. Create one on the Model profiles page." (the "Every ... already listed" case is
gone), its Create link unchanged; radios and CopyField gate on a model being choosable as before. The
names-failed and pool-loading branches are unchanged.

**88.10 The copy choice (brief 81, 83).** Radios "llama.cpp's defaults" / "Another entry's settings"
keep their place, now AFTER the name field; the copy select lists every row of this profile by its
**name** (not the original's name: two rows of one model must be told apart), the same rows the page
holds. `instance-profile-models-copy-from` "Model entry to copy" becomes `Shadow to copy` (value change,
key stays); `instance-profile-models-copy-hint` becomes "Its context, GPUs, layers, batch and cache are
copied. The model profile's own settings are shared, not copied." The select's choose text stays.
The copy choice is the add's `from`; picking a source does NOT change the model select or the name.

**88.11 Retired in 88a.** The code and strings of: the "(listed)" suffix
(`instance-profile-models-add-listed`), the `listed` derivation and the 409 mapping for
`instance-profile-model-listed` (with `api-instance-profile-model-listed` and its mirror in
`src/test/bff.ts`), and the 84.1 to 84.3 tests, which pin behaviour that no longer exists (the tester
removes them and says so). No key is left unused (`strings.test.ts`, `App.test.tsx` "1a strings").

## Slice 88b: Add another Shadow

**88.12 Where.** Each row's actions cell keeps its two icon buttons, in the same order and 40 px boxes
(`copy` icon, then minus). The copy button's accessible name (visually hidden span) becomes new
`instance-profile-shadow-another-row`: "Add another Shadow of {0}" with `{0}` the ORIGINAL's name
(shadowOf), `aria-expanded` true while its form is open, id `<row id>-another`. The key
`instance-profile-duplicate-title` and every `instance-profile-duplicate-*` key are retired (88.18).
It is a Shadow of the same original, so the name says which model, not which row (the row it sits in
is the hardware source, 88.14). The button also carries a `title` tip with the same words
(`instance-profile-shadow-another-row`: pointer users see the name the icon lacks; amended
2026-12-16, as built). (4.1.2 Name, Role, Value:
https://www.w3.org/WAI/WCAG22/Understanding/name-role-value; 2.5.8 Target Size (Minimum):
https://www.w3.org/WAI/WCAG22/Understanding/target-size-minimum)

**88.13 The form in place.** It opens in the row's form place (the remove confirm's: right after its
row, `colSpan` 3), closing that row's remove confirm; one form open at a time with the page's other
forms as today. Labelled by its heading `h3` new `instance-profile-shadow-another-title`: "Add another
Shadow of {0}" (original's name). Content: the name field of 88.2 (same label, same hint, same dirty
rule, but with no select), prefilled by 88.1 with `original` = `shadowOf.name` and `taken` = the page's
rows; the note new `instance-profile-shadow-another-note`: "{1} keeps its own settings. The new Shadow
starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to
{0} reaches both." where `{0}` is the original's name and `{1}` the source row's name; buttons: primary
new `instance-profile-shadow-another-button` "Add Shadow", then `create-cancel`; a `role="status"`
line and the form's alert place. On open the focus goes to the name field with its text selected;
Cancel closes it and returns the focus to the row's button. (2.4.3 Focus Order:
https://www.w3.org/WAI/WCAG22/Understanding/focus-order)

**88.14 One write.** `POST .../instance/{p}/models` `{model: <original id>, name: <trimmed>, from:
<this profile, this row's Shadow id>}`. It makes no model profile. Refusals and statuses are 88.4's,
each under the name field or in the form's alert, with the form kept open. Success: the form closes,
the record is read again, status `instance-profile-model-added-copied` ("{0} added from {1}."), focus
on the NEW row's link. No navigation (as 88.5).

**88.15 Empty name, busy, double press.** As 88.4 (nothing sent, `field-error-required`, focus on
the field; `aria-disabled` everywhere while sending; a second press sends nothing).

**88.16 The 504 case.** The same `instance-profile-shadow-add-unknown` in the form's alert, the form
open with its name kept, the record read again so a Shadow that was made shows (88.4).

**88.17 320 px.** Markup and tab order do not change. The form row takes the row's width, its field
full width, its buttons wrap under it (brief 85.12's rule). The first-column `overflow-wrap: anywhere`
below 480 px (85.12) stays: a Shadow's name is a client-chosen word and may be long. The "Shadow of {0}"
line (`.shadow-of`) and the form's title (`.shadow-another-title`) wrap with `overflow-wrap:
break-word` (amended 2026-12-16, as built: both sit in blocks, not in a flex or grid item, so
`anywhere` is not needed; only a word longer than the line is cut). (1.4.10 Reflow: https://www.w3.org/WAI/WCAG22/Understanding/reflow)

**88.18 Retired in 88b.** Everything that existed for the two-write Duplicate: the form and its
create-model-profile call, `instance-profile-duplicate-*` keys (title, name, name-hint, note, button,
unknown, unlisted, add-unknown, gone, open-list), `instance-profile-duplicating`,
`instance-profile-duplicated` (the arrival notice, 85.11, and its in-memory hand-over), the Notice row
of an unlisted copy and its CSS (`td.unlisted-cell`, `p.unlisted-actions`, brief 87's 86c probe
`duplicate-alert-cell` and `duplicate-notice-span`), and their tests and UX states (88.30). Existing
Duplicate copies stay independent model profiles: nothing converts them.

## Slice 88c: the entry page, the model profile page, the check

**88.19 The entry page's head.** The page is keyed by the Shadow id (`#/profiles/instance/<p>/models/<m>`,
`<m>` the Shadow id). Its `h1` is the Shadow's `name`. Below it, `instance-profile-entry-summary` becomes
"A Shadow of {0} in the instance profile {1}, on the server profile {2}." (`{0}` the original's name,
`{1}` and `{2}` linked as today: split each text on its placeholder, as `Summary` does). The name is
**read only**: no input, no pencil, no rename button. New `instance-profile-entry-name-locked`: "Clients
select it by the name {0}. The name is fixed when a Shadow is added." as a muted line after the summary.
(`{0}` the Shadow's name; plain muted text, monospace waived, amended 2026-12-16, as built: the
name is in a sentence and the page's `h1` shows it.) The model-info read is asked with `shadowOf.id`, not the
Shadow id.

**88.20 What this page sets.** `instance-profile-entry-split` becomes: "This page sets this Shadow's
context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the
model profile {0}, shared by every Shadow of it." `{0}` a link to the model profile page, text the
original's name. `instance-profile-entry-duplicate-hint` becomes: "To serve this model again here with
other hardware settings, use Add another Shadow in the list of {0}." `{0}` links the instance profile
page, text its name. Cards, Common first, the Save bar, the copy panel (86e: its select lists the
profile's Shadows by name) and the Restart offer are unchanged. The `{0}` lead of the page's back link
`instance-profile-entry-back` stays.

**88.21 Entry not found.** An unknown Shadow id (a removed one, a stale link, the old URL of an entry
keyed by the model id, which the migration re-keyed) answers the existing `instance-profile-entry-missing`
"{0} is not in the instance profile {1}." with `{0}` the id from the URL (a Shadow's name is unknown
when it is gone). Add to it a link to the instance profile's page text `instance-profile-entry-back`
(it is the way out; the page already has the back link, so only keep it present in this state).

**88.22 The model profile page: Shadows.** `shadows` replaces `usedBy` in the placement note (85.4,
`model-profile-placement-elsewhere`/`-none`):
- `shadows` not empty: `model-profile-placement-elsewhere` new text "Context, GPUs, layers, batch and
  cache are set for each Shadow of this model, in the instance profile that holds it:" then a list
  (`ul`) with one item per Shadow, in the reply's order: new `model-profile-shadows-item` "{0} as {1}"
  with `{0}` a link to the instance profile's page (`#/profiles/instance/<profile>`), text `profileName`,
  `{1}` the Shadow's name in monospace. Several Shadows of one profile are several items. (1.3.1.)
- `shadows` empty: `model-profile-placement-none` becomes "No instance profile serves this model yet:
  add it to one in {0}, which asks the name clients select. Until then it is only a template." `{0}`
  links `#/profiles/instance`, text `nav-instance-profiles`.
- A reply with no `shadows` (an older bff) is read as empty and the page does not fail (additive).

**88.23 Delete is disabled while a Shadow exists.** With `shadows` not empty the Delete button (and
Delete with files) takes the existing disabled pattern (`aria-disabled="true"`, `modelProfileInUseReason`
tip, nothing sent; the Save bar's delete is text in the bar): the reason text becomes new
`model-profile-delete-blocked`: "Cannot be deleted while it has Shadows: remove each from its instance
profile first, listed above." shown as the visible tip line beside the button (not only a tooltip), so
touch users read it. The reason is tied to the button by `aria-describedby`. Nothing is sent. If the
page still gets 409 `model-profile-assigned` (a Shadow added since the page was read), the existing
refusal line shows `api-model-profile-assigned` with its new text (88.24) and the page reads the
record again so the list shows the new Shadow. (4.1.2; 3.3.1.)

**88.23b (accepted addition, coordinator 2026-12-16).** The model profile LIST page also reads the list again after a 409 `model-profile-assigned` on a row's delete, as the page does in 88.23, so a Shadow added since shows.

**88.24 The keyed refusal's words.** `api-model-profile-assigned` becomes "{0} has Shadows in {1}, so it
cannot be deleted. Remove each Shadow from its instance profile first." `{0}` the model profile's name,
`{1}` the reply's `args` as the page fills them today (the bff names the instance profiles).

**88.25 The model profile list.** Untouched: no Shadow row, no count, no `usedBy` column change
beyond what the bff answers (its `usedBy`/`assignments` stay the instance profiles that hold a Shadow,
so the list's "used by" chips keep working; if the bff drops them, the list shows none and the coder
reports it). No criterion adds anything. (Out of scope: showing a Shadow count on the list.)

**88.26 The instance profile list and tiles.** Untouched: `models` stays a list of original ids, each
once, so the count a profile shows is its number of distinct models, not of Shadows. The profile page's
heading counts nothing new. (Choice 4: a Shadows count on the list is the next slice if wanted.)

**88.27 Arrival and URLs.** Entry links built by the page use the Shadow id from the record; the old
`#/profiles/instance/<p>/models/<model id>` hash of a pre-Shadow entry answers 88.21 until the user
opens the row. No redirect (the migration re-keys at the manager's start; a bookmark breaks once).

**88.28 Accessibility, all slices.** WCAG 2.2 AA is the floor: every name field is a labelled input
with its hint by `aria-describedby` (1.3.1, 3.3.2); each refusal is a `role="alert"` mounted with
the field and carries the field's `aria-invalid` (3.3.1); statuses are `role="status"` mounted empty
(4.1.3); the buttons keep the 40 px box (2.5.8); the disabled Delete keeps its reason visible and
described, not a tooltip alone (1.4.13 Content on Hover or Focus:
https://www.w3.org/WAI/WCAG22/Understanding/content-on-hover-or-focus); focus order is the visual
order: select, name, radios, copy select, Add, then each row's link, Add another, remove (2.4.3); the
focus returns to the control that opened a form (2.4.3), and after an add lands on the new row's link
(2.4.11 Focus Not Obscured: https://www.w3.org/WAI/WCAG22/Understanding/focus-not-obscured-minimum,
checked against the sticky bar). A screen reader hears, for a row: the name link, then "Shadow of
Qwen4-35B", then the Placement text, then "Add another Shadow of Qwen4-35B, button, collapsed", then
"Remove Qwen4-35B_cp01 from this instance profile, button".

**88.29 Strings, all slices.** New keys (add to `fe/src/strings/en_US.json` and the mirror of any in
`fe/src/test/bff.ts`):

| Key | English |
| --- | --- |
| `instance-profile-shadow-name` | Name clients select |
| `instance-profile-shadow-name-hint` | Clients ask for the model by this name. It cannot be changed later. Letters, digits, '.', '-' and '_'. |
| `instance-profile-shadow-name-taken` | This instance profile already serves a model as {0} (names are compared without letter case). Pick another name. |
| `instance-profile-shadow-adding` | Adding… |
| `instance-profile-shadow-add-unknown` | The manager did not answer in time, so the Shadow may or may not have been added. Read the list below. |
| `instance-profile-shadow-of` | Shadow of {0} |
| `instance-profile-shadow-another-row` | Add another Shadow of {0} |
| `instance-profile-shadow-another-title` | Add another Shadow of {0} |
| `instance-profile-shadow-another-note` | {1} keeps its own settings. The new Shadow starts with its context, GPUs, layers, batch and cache and serves the same model profile, so a change to {0} reaches both. |
| `instance-profile-shadow-another-button` | Add Shadow |
| `instance-profile-entry-name-locked` | Clients select it by the name {0}. The name is fixed when a Shadow is added. |
| `model-profile-shadows-item` | {0} as {1} |
| `model-profile-delete-blocked` | Cannot be deleted while it has Shadows: remove each from its instance profile first, listed above. |

Changed values (key stays): `instance-profile-models-remove-row` "Remove {0} from this instance
profile" (now the Shadow's name); `instance-profile-models-remove-question` (88.8);
`instance-profile-models-intro` (ends "use Add another Shadow to serve it again with other settings.", accepted by the coordinator, built in 88a); `instance-profile-models-add-none` (88.9); `instance-profile-models-copy-from` "Shadow to copy" and
`instance-profile-models-copy-hint` (88.10); `instance-profile-entry-summary`, `-split`,
`-duplicate-hint` (88.19, 88.20); `model-profile-placement-elsewhere`, `-none` (88.22);
`api-model-profile-assigned` (88.24). Retired: `instance-profile-models-add-listed`,
`api-instance-profile-model-listed`, and every `instance-profile-duplicate-*` and
`instance-profile-duplicat*` key named in 88.18 and `instance-profile-duplicate-title`.

**88.30 UX check states and the stub.** The stub (`fe/ux/stub.py`) gains: `name` and `shadowOf` on
the entries it answers (8-hex Shadow ids, a model's own name as the first Shadow's name), a second
Shadow of `Qwen3-27B` in `coder` named `Qwen3-27B_cp01` (so the prefill skips to `_cp02`), `shadows`
on the model profile document (`default` and `coder` each hold one), the add taking `{model, name,
from}` and answering 201 `{id, name}` or 409 `profile-name-taken` for a name the profile has (compared
ignoring case) and 422 `invalid-model-profile-id` for a bad one; the retired Duplicate stub values
(`dup=ok|gone`, the listed 409) go. New states (`STATES` in `fe/ux/check.js`; wait on the page's
words with `S[key]?.replace(...)`, never a bare `.replace`):
- `shadow-add-form`: `session=admin`, `#/profiles/instance/coder`, open the add form, choose
  `Qwen3-27B` (`script` step), expect the name field prefilled `Qwen3-27B_cp02` and no option
  containing "(listed)".
- `shadow-add-taken`: the same, overtype the name to `qwen3-27b_CP01`, press Add, wait the alert
  `instance-profile-shadow-name-taken` text before `{0}`; expect the field `aria-invalid`.
- `shadow-add-done`: the same with the prefill, press Add; wait the status `instance-profile-model-added`
  text after `{0}`, and a row `Qwen3-27B_cp02` with "Shadow of Qwen3-27B".
- `shadow-another-form`: open the row's Add another Shadow (`tr:has(a:text-is("Qwen3-27B"))
  button:has-text("Add another Shadow")`), wait the note's lead text, expect the prefill `Qwen3-27B_cp02`.
- `shadow-another-done`: press Add Shadow, wait `instance-profile-model-added-copied` text.
- `shadow-remove`: remove `Qwen3-27B_cp01` through its Confirm; wait the removed status.
- `shadow-entry`: `#/profiles/instance/coder/models/<shadow id>` (the stub's fixed id; brief corrected 2026-12-16: the route has `/models/`, the first text lacked it): h1 is the name, no
  text input labelled with the name, the locked line, `#instance-profile-entry-split a` to the model
  profile.
- `shadow-entry-missing` (route `.../coder/models/deadbeef`): an unknown id answers `instance-profile-entry-missing`.
- `model-profile-shadows`: on `Qwen3-27B`'s page, `ul` with two items in `p.intro`'s section, Delete
  `aria-disabled="true"` and the visible `model-profile-delete-blocked`.
- `model-profile-shadows-none`: the default model with `shadows: []`, Delete enabled and the `-none`
  text.
Also adapted (added in review, 2026-12-16): `instance-profile-add-copy` must choose a model first (the radios show only once one is chosen), and `instance-profile-remove` must click the minus (`.ot-add:not(.ot-duplicate)` now matches the Add another button). The retired states (`instance-profile-add-listed`, the five `instance-profile-duplicate-*`, the
`model-profile-placement-*` ones, rewritten into the two above) are removed. Each new state passes axe at
1280 and 320 px, light and dark, in the three engines, with no sideways scroll, and carries a
scrollWidth vs clientWidth probe on the Models table at 320 px (the playbook's pitfall: a clipped line
passes axe). Run the check once, at the end of 88c (about 35 min per engine).

## Choices taken (to review)

1. **No cleaning of the prefill.** A model profile label with a space prefills as typed and the manager's
   422 shows on the field; sanitising would add a rule the user did not give.
2. **The form stays open on the model just added** and re-prefills, so a second Shadow of one model is two
   presses; the alternative (reset the form) costs a re-choose.
3. **Adding stays on the instance profile page**, with a status and the focus on the new row; the old
   Duplicate went to the entry page. A Shadow starts with llama.cpp's defaults or a copy, so there is
   nothing the user must set at once.
4. **No count of Shadows on the instance profile list or the model profile list** now; both keep their
   meaning (distinct models). A count is one criterion if wanted.
5. **In place, not a dialog**, for the name (the design guide's rule), though the user wrote "dialog".
6. **The copy select lists Shadows by their own names**, not by the original's, since two rows of one
   model must be told apart.
7. **A model profile's `shadows` list links the instance profile**, one item per Shadow, not the entry,
   since the user must remove it there (the entry page is one more click).
8. **Delete stays visible but disabled** with its reason on screen, rather than hidden or clickable to
   a refusal, as the existing disabled-with-tip pattern does; the 409 is the safety net.

## Out of scope

Renaming a Shadow (locked by rule); converting Duplicate copies; showing Shadows in the model profile
list; a Shadows count; `pai`'s CLI (slice 5); bench's `--model-profile` handling; any bff or manager
change; moving a Shadow to another instance profile; a model profile's own Duplicate (S17, unchanged).
