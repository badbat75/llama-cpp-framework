# Brief 112: small advice, ruled (PLAN steps 20, 23, 26 (2) and (3), 35 bullet 2, 37 items 1 and 2)

The coordinator ruled these on 2026-12-18 (the user: decide everything, review tomorrow; each item is
small and reversible). Criteria are `SA112.N`; test names cite `112 SA112.N`. Step 37 items 3 (Placement
ids at 320 px) and 4 (a Strata tile mark) are out of scope and stay in the plan.

Measured on the current build (`build/ux-review/sa112/files.js`, Chromium, stub `ple=1&projector=rows&draft=file`,
the model page `Qwen3-27B`, 2026-12-18). Screenshots: `build/ux-review/sa112/crop-1280.png`, `crop-320.png`.

## Part A. A visible close for the add form's branches without Add (step 20)

What exists (`fe/src/InstanceProfilePage.tsx` 2163 to 2410): the instance profile's Configurations `+` opens
an in-place `form`. Only the select branch draws the `.save-actions` row (Add, Cancel). The other branches
draw no button that closes the form: add-none (`instance-profile-models-add-none` and a link to the Model
profiles page), names-failed (`unnamedLeft`: the names-failed line and Read again), and also, not named by the
plan, the pool read in flight (`instance-models-loading`) and the pool read failed (its text, and Sign in when
the session ended). Escape closes every branch (`closeAdd`, line 2175: not while an add or a prepare runs), and
the `+` does not toggle it (81.8). A mouse or touch user in those branches has no way out but leaving the page.

Design: one rule instead of a branch list, because it is the smallest code and leaves no branch behind.
The loading and read-failed branches go beyond the plan's two on purpose: they are the same dead end.

**SA112.1** The open add form ends with a `.save-actions` row in **every** state except while the prepare card
is chosen (`choosingPrepare`: the card has its own Cancel, 99.1). In the select branch the row is today's (Add
`.primary`, then Cancel). In the add-none, names-failed, loading and read-failed branches the row holds **one**
button: Cancel, `type="button"`, `.secondary`, text `confirm-cancel` ("Cancel", existing key), and no Add. The
row is the form's last element child; the branch's own content (the add-none link paragraph, Read again, Sign
in) comes right before it.

**SA112.2** Cancel there does what Escape does (`closeAdd`): the form unmounts, the focus goes to the
section's `+` (88.28), and no request is sent (no `POST`/`PUT`/`DELETE`; a pool read in flight is not
awaited, its answer changes nothing visible once the form is gone). Escape keeps working as today.

**SA112.3** Keyboard and screen reader. Tab order inside the form: add-none: the Model profiles link, then
Cancel; names-failed: Read again, then Cancel; read failed with an ended session: Sign in, then Cancel;
loading: Cancel only. Cancel is announced "Cancel, button" ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)).
Its box is at least 40 px tall (the sheet's `button` rule; [2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)
asks 24). The row sits `--space-3` under the item above it, as the select branch's row does (DESIGN.md principle 9).
No WCAG criterion demands a pointer equivalent of Escape; this follows `fe/DESIGN.md` 5.2 "Dialog" (a visible
button does what Escape does) for in-place forms too (preference).

**SA112.4** Pins that flip, to be rewritten, not deleted (`fe/src/InstanceProfiles82.test.tsx`):
- `BRANCHES` add-none (lines 240 to 262): "the link paragraph ends the form" becomes "the `.save-actions` row
  ends the form and the link paragraph is its previous sibling"; "no `.save-actions` row" and "no Cancel button"
  become "a `.save-actions` row holding exactly one button, Cancel"; "no Add button" stays. The comment
  "Ruling (a) of 82.3 stands" becomes "superseded by 112 SA112.1".
- `BRANCHES` names-failed (lines 270 to 276): "Read again ends the form" becomes "the `.save-actions` row ends
  the form and Read again is the last button before it".
- Grep `fe/src/*.test.tsx` for other `no Cancel` / `lastElementChild` pins on this form before writing; none
  others found on 2026-12-18.

UX check (`fe/ux/`): the stub gains a key **`modelpool`**: `rows` (default: today's answer of
`GET /api/profiles/model`), `empty` (`[]`), `unnamed` (one llama.cpp row with id `0badc0de`, which
`/api/profiles/names` does not name). Two new states on `#/profiles/instance/office`, each opening the form
with `IP_ADD` and waiting for `main form .save-actions button:text-is("${S['confirm-cancel']}")`:
`instance-profile-add-none` (`modelpool=empty`, expect `main form` to have the text of
`instance-profile-models-add-none`) and `instance-profile-add-unnamed` (`modelpool=unnamed`, expect the
text of `names-failed`).

## Part B. The add-none text (step 23 advice 1)

**SA112.5** **No change.** The advice was written against the old text "Every model profile is already listed.
Create one on the Model profiles page.", which misdescribed the branch. Step 31 (afe791fd, 2026-12-16) already
replaced it with today's `instance-profile-models-add-none`: "There is no model profile to add. Create one on the
Model profiles page.", which is true in that branch (no model profile of this engine has a name, and an unnamed
one is the names-failed branch instead). The plan's proposal adds the word "named", which a user cannot act on
(every profile the user made has a name). Step 23 closes with no code. If the coordinator still wants the
plan's words, the change is the one value in `fe/src/strings/en_US.json` line 157 and `fe/src/test/bff.ts` line
490, and the literal in `fe/src/Shadows88a.test.tsx` line 940; no UX state pins it.

## Part C. Why a Strata scan card cannot start (step 35 bullet 2)

What exists (`fe/src/StrataPrepare.tsx`): for a build the scan answers with `custom: true`, `canStart: false`
and `missing: []` (ggml-org's Q8_0, UkisAI's plain Swift GGUF), the card says, in this order: the status
"Strata found {0} to prepare." (`prepare-scanned`), the muted line `prepare-custom` "Strata has no known recipe
for this fine-tune: it is prepared as a custom model and named by the name below." (false here: it will not be
prepared), the Found list, the MTP and picture reader switches, the size line, the name field, the adds-to line,
and at the end `prepare-cannot-start` "Strata cannot prepare this model: its scan found no usable build.", with
Prepare `aria-disabled` and described by that line. The user meets two contradicting sentences, fills a name
for nothing, and is not told what to do.

Data: `GET /api/strata/scan` (`fe/briefs/api-contract.md`, "GET /api/strata/scan") gives `custom`, `canStart`,
`missing`, `title`, `family` per build. That is enough to tell this case apart. **No new field is needed.** The
catalog's names are not in the answer, so the text carries them (see the question at the end).

**SA112.6** The case is a build with `custom === true && canStart === false && missing.length === 0`. Only this
case changes; a build with missing files (99.6) and a non-custom build that cannot start keep today's card
exactly (`prepare-cannot-start` included).

**SA112.7** In that case:
- the status line reads `prepare-scanned-outside` with the build's title (one build) instead of
  `prepare-scanned`; with several builds the status stays `prepare-scanned-many` (the choice is still open);
- `prepare-custom` is not drawn, and neither is `prepare-cannot-start`;
- in `prepare-custom`'s place (after the build choice, before Found) a `div.notice` with the id Prepare's
  `aria-describedby` already uses for the cannot-start reason holds, in one inner `div` (the notice is a flex row,
  as the missing notice does it, 99.6): a `p` with `prepare-outside-catalog`, then a `p` with
  `prepare-outside-catalog-next`, whose words `prepare-models-link` ("Model profiles", existing) are a link to
  `#/profiles/model` (split the text on those words, as `missingBefore`/`missingAfter` do). No Scan again
  button: scanning the same file again cannot change the answer.

**SA112.8** In that case the card draws **only**: the title, the status, the build choice when there are
several, the notice, the Found list, and the `.save-actions` row (Prepare `aria-disabled="true"` and described by
the notice, Cancel enabled). Not drawn: the MTP switch and its hint, the picture reader switch and its hint, the
size line (`prepare-writes*`), the name field, `prepare-adds-to*`. Reason: they are choices for a start that cannot
happen ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions): no input asked for nothing). Pressing
Prepare sends nothing. Cancel closes the card as today. With several builds, picking one that can start brings
the options back.

**SA112.9** Screen reader: the status line (`role="status"`, already polite) announces `prepare-scanned-outside`
([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)); the notice is static text, not an alert; Prepare's
description is the notice's text. The reason is words, not colour ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
At 320 px and 200 % text the notice wraps with no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

UX check: the stub's `scan` gains `custom`: one build, `custom: True`, `canStart: False`, `missing: []`, the
same files. New state `prepare-add-custom` (as `prepare-add-ready`, `probe: 'prepare-card-geometry'`,
`set: 'session=admin&engines=two&scan=custom'`), its last `then` waiting for
`main form :text("${S['prepare-outside-catalog']?.slice(0, 20)}")`.

## Part D. One shape for the four path fields with Browse (step 37 item 1)

Measured (Chromium, 100 % text):

| Field | 1280 px | 320 px |
|---|---|---|
| Model file, MMProj file, Draft Model file | input 358 px wide; Browse **under** it, 8 px below, left-aligned, 117 x 40 px | input 238 px; Browse under, 117 x 40 px, left-aligned |
| Per-layer n-gram table (`ple`) | textarea **248** px; Browse **beside** it, top-aligned, squeezed to **98 x 40 px: its word "Browse" overflows the pill's right edge** (crop-1280.png) | textarea 238 px; Browse under it, **full row**, 238 x 40 px |

Choice: **Browse under the control, at its own width, left-aligned, at every width**: the three pickers'
shape, which `fe/DESIGN.md` 5.2 already states ("Each file choice has Browse `--space-2` under its combobox").
Why not beside: beside takes ~130 px from a path field in a 358 px column (36 % less of each path visible), and
the `ple` row proves it squeezes the button until its word overflows. Under costs 48 px of height and keeps the
whole column for the path. One shape at both widths also drops the 45em media rule.

**SA112.10** The `ple` row's Browse sits under the textarea at 1280 and at 320 px: its top is the textarea's
bottom + 8 px (`--space-2`, the row gap) within 1 px, its left edge the textarea's left within 1 px, its width
its content's (equal to the MMProj Browse's width within 1 px; 117 px measured), not the row's. The textarea
takes the row's full width (358 px at 1280, 238 at 320, within 1 px). Browse's `scrollWidth <= clientWidth`
(its word inside the pill). Tab order is unchanged (textarea, Browse). The textarea keeps 103.2 (two to eight
rows, then scrolls; `field-sizing: content`; `max-height: 8lh`).

Pins that flip: `fe/src/ModelProfilePle103.test.tsx` line 420 (103.6: "a rule sets `flex-wrap: wrap` below
45em") becomes "no rule of the textarea's row sets `flex-wrap: nowrap`, at any width". `fe/ux/check.js`
`pleField` (line 9549): the `w >= 1280` branch and the `else` branch merge into the checks of SA112.10 at every
width (top = bottom + 8 within 1; left within 1; width within 1 of the MMProj Browse's, found by the
`Browse files for MMProj file` name or the `.field` whose label is `model-profile-mmproj-file`'s text; Browse not
overflowing). The states `model-profile-ple` and `model-profile-ple-two` keep their names.

**SA112.11** The Model file, MMProj and Draft model fields do not change (their boxes as measured above, within
1 px). `fe/src/HearthTokens.test.ts` H1a.12 needs no amendment: no min-height or min-width is added.

## Part E. The 8-row cap said in the hint (step 37 item 2)

**SA112.12** `model-profile-ple-hint` gets a second sentence. The hint is in the textarea's
`aria-describedby`, so a screen reader hears it too ([3.3.2](https://www.w3.org/TR/WCAG22/#labels-or-instructions)).
Pins that flip: `fe/src/ModelProfilePle101.test.tsx` line 34 and `fe/src/ModelProfilePle103.test.tsx` line 45
(the literal), `fe/src/test/bff.ts` line 1366. The same key is the row's hint in `pleRow()`
(`fe/src/ModelProfileCards.tsx` 1787); both places show the new text.

## Part F. The shared-file refusal lists the other profiles (step 26 (2) and (3))

What exists. The manager refuses a delete with files whose file another profile links:
`model-profile-file-shared` with two values (`crates/manager/src/manager/remove_files.rs` 252 to 256):
`[name, shared_others(...).join(", ")]`. `args[1]` is therefore **one string**: the other profiles' display
names (`used_by`), sorted, deduped by name, joined with `", "`. The bff passes the values through unchanged as
`args` (`crates/bff/src/model_profiles.rs` `delete_failure`, 1018 to 1029: one arg per value, 409). The web
already shows `args[1]` since brief 105 (`fe/src/RowDelete.tsx` 133 to 146,
`api-model-profile-file-shared-with`: "{0} is also used by {1}, so nothing was removed. ..."), so step 26 (2)
is met as a joined line. What is wrong is (3): a profile name may contain `", "` (only control characters are
refused, `profile_ids::display_name`), so "a, b" reads as two profiles, and no client can split the joined
string back. Same-name duplicates (deduped in `used_by`) and "only the first shared file is named" stay as
they are (manager side, noted in the plan).

**SA112.13 (manager, routed separately; the web criteria below need it).** The refusal's values become
`[name, profile1, profile2, ...]`: the file, then one value per other profile (display name, sorted as today),
never joined. The bff needs no code change (it already maps value to arg one by one); `fe/briefs/api-contract.md`
line 921 reads `[path, profile...]`. The command line keeps its text: `crates/core/src/checks.rs` 346 fills
`model-profile-file-shared` with value 0 and the values from 1 joined by `", "` (a terminal line, where a list
has no form; cli.toml unchanged). The manager's unit test pins a profile name holding `", "` as one value.

**SA112.14** The web reads `args[1..]` as the profiles: each non-empty string one profile, in the order given.
With at least one, the alert is a `div` with `role="alert"` holding a `p` with the new key
`api-model-profile-file-shared-by` (`{0}` the file's base name, as today) and, right after it, a `ul` with one
`li` per profile, its text the name whole (a name with `", "` stays one item), `overflow-wrap: anywhere`. One
profile is a list of one (one key, no plural form). With none (`args` of length 1, an older manager), the alert
is today's `api-model-profile-file-shared` paragraph, no list. A manager older than SA112.13 sends the joined
string as one value: it shows as one item, still readable; no splitting in the web.

**SA112.15** Every surface that shows this refusal uses it: the list's confirm group (`RowDelete.tsx`
`RowConfirm`, line 332), the model page's delete in the Save bar (`ModelProfilePage.tsx` `setDeleteAlert`, ~2521)
and the copy delete (`PrepareDone.tsx` 420, which focuses its alert: the focused element becomes the `div`,
`tabIndex={-1}`, so its whole content is read). Everything else of 48.31 and 105.12 holds: nothing removed, the
group stays open, the files are read again with that box disabled, the focus stays where it goes today. The
`DeleteAnswer` group variant carries the profiles as a `string[]` beside `text`, not inside it. A screen reader
hears the sentence, then "list, N items" and each name ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
[4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)). The list's `ul` takes the page's list spacing; at 320 px
no sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)), and the Save bar's grown height is covered
by its `scroll-padding` rule (`fe/DESIGN.md` 4, Sticky save bar; [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).

**SA112.16** Pins that flip: `fe/src/StrataFollowUps105.test.tsx` 105.12 (705 to 712): args
`[VISION_PATH, 'coder', 'Qwen4, vision']` give the `p` with `api-model-profile-file-shared-by` and a list of
exactly two items, `coder` and `Qwen4, vision`; the guard test (714 to 721) stays. `fe/ux/stub.py` 3357
(`sharedfile=six`) answers the six names as six values, one of them `c-three, d` (a comma inside a name); the
state `model-profile-shared-alert-105` (`fe/ux/check.js` 772) waits for
`.save-bar [role="alert"] li:text-is("c-three, d")` and expects six `li`. `api-model-profile-file-shared-with`
leaves `en_US.json` and `fe/src/test/bff.ts` 480.

## Strings (`fe/src/strings/en_US.json`)

Changed:

    "model-profile-ple-hint": "Extra GGUF shards for the model, comma separated; paths may live anywhere. The box grows to eight rows, then scrolls."

New (beside the other `prepare-*` keys):

    "prepare-scanned-outside": "Strata found {0}, a build outside its catalog.",
    "prepare-outside-catalog": "Strata prepares only the builds in its catalog: Unsloth's UD builds, ISTA-DASLab's, SC117's and UkisAI's GSQ-RCO builds. This file is not one of them, so Strata cannot prepare it.",
    "prepare-outside-catalog-next": "Download one of those builds with the llama.cpp download on the Model profiles page, then prepare that model profile.",
    "api-model-profile-file-shared-by": "{0} is also used by the model profiles below, so nothing was removed. Its box is now unavailable: delete again without it."

Removed (Part F): `api-model-profile-file-shared-with`.

Unchanged and reused: `confirm-cancel`, `prepare-models-link`, `instance-profile-models-add-none`.
No em-dash in any of them. "eight" is a word, not a number to format.

## Files the coder touches

`fe/src/InstanceProfilePage.tsx` (A), `fe/src/StrataPrepare.tsx` (C), `fe/src/index.css` (D: the textarea row
wraps, the textarea `flex-basis: 100%`, the 45em block and `nowrap` go), `fe/src/strings/en_US.json` (C, E, F), `fe/src/RowDelete.tsx`, `fe/src/ModelProfilePage.tsx` and
`fe/src/PrepareDone.tsx` (F). Routed apart (SA112.13): `crates/manager/src/manager/remove_files.rs`,
`crates/core/src/checks.rs` and `fe/briefs/api-contract.md` line 921. The
tester: the tests named above, `fe/src/test/bff.ts`, `fe/ux/stub.py` (`modelpool`, `scan=custom`),
`fe/ux/check.js` (three new states, `pleField`, `model-profile-shared-alert-105`; `stub.py` `sharedfile=six`).

## Out of scope

Step 37 (3) and (4); a catalog list served by the bff (question below); the non-custom cannot-start card;
the add form's select branch.

## Questions only the user can answer

1. The catalog's names (Unsloth UD, ISTA-DASLab, SC117, UkisAI GSQ-RCO) come from `PLAN.md` step 35, not from
   Strata's source, which is not in this checkout: are they right, and is a list in the strings file
   acceptable, knowing it goes stale when Strata's catalog grows? The alternative is a bff field (Strata's
   catalog as data), a separate slice.
