# Brief 121: one model profile for every engine (step 32, NB8; designer, 2026-12-18)

Criteria **MP121.n** (NB8a list, NB8b page, NB8c engine actions). The bff contract it needs is the
**proposed** section "NB7: one model profile for every engine" in `api-contract.md`: NB7 builds it first, with route
tests. No em-dashes. Edit no code here.

Sources: `ARCHITECTURE.md` "Engine-neutral model profiles" points 2, 3, 6, 7, 9, 11, 13; `PLAN.md` step 32 (the
coordinator's rulings: the save verb `UpdateModelProfile(As)`, the form remove refusal `model-profile-assigned`);
the manager as built (`crates/manager/src/manager/service.rs` `update_model_profile` 4017,
`remove_model_profile_form` 4187, `refuse_shadowed_form` 3734; `crates/core/src/client.rs` 1463 to 1495, 1702);
briefs 98, 98c (Strata model profile), 99 and 99b (the prepare, the copy offer), 41 (409 keeps the edits), 93 (Used by).

## 0. What exists today (measured 2026-12-18, Chromium, stub `engines=two`, `build/ux-review/121/measure.js`)

| Page | 1280 px: height, tab stops | 320 px: height | Structure |
| --- | --- | --- | --- |
| Model profiles list (`stratamodels=one`) | 900 (fits), 19 | 1061 | Filter; table Model profile (name, tags muted under it), **Engine** (sortable, one engine per row), Used by, Actions (the minus); `+` under it. One row per engine pool section: a model on both engines is two rows. |
| llama.cpp page `Qwen3-27B` | 4116, 93 | 6014 | Back link, `h1` + pencil, summary "Engine llama.cpp, model X", **Prepare for Strata** (y 245), Used by, Expand/Collapse all, 9 cards (Tags, Assets, Embeddings, Cache reuse, Chat / reasoning, **Sampling overrides** at y 2126, Advanced, Vision, Speculative decoding), jump rail, Save bar (Discard, Save changes, Delete model profile). |
| Strata page `strata-a` | 1639, 34 | 2190 | Back link, `h1` + pencil, summary "Engine Strata, pack qwen", Used by, 4 cards (Tags, Model files, Speculation, **Sampling and reasoning**), Save bar. No jump rail, no Expand/Collapse all. |

Findings on the way (not caused by step 32): the list's Engine cell of an **installed** Strata row shows the raw id
`strata`, while the uninstalled one shows "Strata (not available)": DESIGN 2.2 says display names come from
`engine-name-<id>`; MP121.2 fixes it by construction. The llama.cpp page spells "Repeat penalty", Strata's "Repetition
penalty", the same setting under two names: MP121.7 gives it one.

What each part of the new page replaces:

| New | Replaces |
| --- | --- |
| List: one row per model profile, **Engines** cell with one badge per form | Engine cell, one row per engine pool section |
| Page head: **Engines** row (badges, then **Add to Strata**) | The summary line "Engine X, model Y" and the **Prepare for Strata** button (the button keeps its place under the head) |
| Part **Every engine**: Tags card, **Sampling and reasoning** card (the 7 neutral keys) | llama.cpp's Sampling overrides card and Reasoning effort row; Strata's Sampling and reasoning card; both pages' Tags card |
| Part **llama.cpp**: its cards as today without the neutral keys; Backend sampling moves to Advanced | The llama.cpp page's cards |
| Part **Strata**: Model files, Speculation | The Strata page's cards |
| **Remove from <engine>** in each part's heading row (two forms only) | Nothing (new) |
| Prepare card without a name | The prepare card's name field (`prepare-name`) |

## 1. Decisions (designer; each a preference unless a criterion is cited)

- **D1 One page, one Save bar.** The record and every form are edited on one page and saved by one Save changes
  (principle 6): the bff splits the save into one `UpdateModelProfile` per form (contract). Two Save bars on one page
  would ask the user which one saves the sampling.
- **D2 Parts only where they tell something apart.** The engine rule (DESIGN 2.2): on a node with one engine and a
  llama.cpp-only profile there are no part headings and no Engines row; the page is today's llama.cpp page with the
  Sampling and reasoning card second, after Tags. Parts (an `h2` each) are drawn when the node lists two engines or the
  profile has a form that is not llama.cpp's.
- **D3 The add sits at the top, the remove in its part.** Add to Strata is a common next step after a download
  (principle 7: 1 click from the page, as today's Prepare for Strata); Remove from <engine> is rare and destructive, so
  it sits in the heading row of the part it removes, beside what it removes (principle 10), with a Confirm in place.
- **D4 Remove only what is not the last.** Remove from <engine> is drawn only on a profile with two forms; with one,
  the Save bar's Delete model profile is the way (principle 4). A profile with no form (a hand edit or a crash between
  two files, ARCHITECTURE point 2) shows a Notice and is deleted from the list.
- **D5 No merge action** (user, 2026-12-18; ARCHITECTURE point 11). Two profiles of one model stay two rows until
  the hand merge.
- **D6 The copy offer stays where it is true.** The prepare's done row offers to delete "the llama.cpp copy"
  (brief 99b) by deleting a profile. Once the prepare adds the Strata form to the SAME profile (a migrated node), that
  delete would remove the Strata form too: the offer is not drawn when the job's `profile` equals its `source`.
  Freeing the llama.cpp file then is a later slice (it needs a manager verb that removes a form with its files).
- **D7 Unsaved edits block the engine actions.** Add to Strata keeps today's saved-file note; Remove from <engine> is
  `aria-disabled` with its reason while the page has unsaved edits, so a remove never races a pending save.

## 2. NB8a: the list and its readers

- **MP121.1** `GET /api/profiles/model` rows carry `engines` (contract); the list shows one row per profile. The
  column `model-profiles-column-engine` becomes `model-profiles-column-engines` "Engines", still sortable (sort key:
  the badges' texts joined by ", ", llama.cpp first).
- **MP121.2** The Engines cell is a `ul.chips` (`role="list"`) of **fixed chips** (DESIGN 5.2 Chip: no button,
  `--surface` fill, transparent border), one per entry of `engines` in llama.cpp, Strata order, each the engine's display
  name (`engine-name-<id>`); an entry with `available: false` reads `model-profiles-engine-not-available` ("Strata (not
  available)") in `--muted`. A row with `engines: []` shows `model-profiles-no-engine` "No engine" in `--muted`, no
  list. The list is named by the column header (`aria-labelledby` the `th`'s id), so a screen reader hears "Engines,
  list, 2 items, llama.cpp, Strata" ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- **MP121.3** Below 480 px (today's fold rule, `fe/src/index.css` `@media (max-width: 479.98px)`) the Engines column
  folds as today's Engine column does, and the name cell's second line says the forms as **muted text**, the engine
  words of MP121.2 joined by ", " (`llama.cpp, Strata`, `Strata (not available)`), wrapping at its spaces, or "No
  engine": not chips. Measured in the NB8a review (2026-12-18): chips there keep their full width ("Strata (not
  available)" 180 px), widen the name column from 134 to 196 px and push the delete buttons 26 px past the table's box
  in all three engines. No sideways scroll at 320 px, the delete buttons inside the table's box
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).
- **MP121.4** The row's minus keeps its rules (disabled with its tip while `usedBy` names one); for a row with two
  engines its confirm question is `model-profiles-delete-question-both` (it says both forms go).
- **MP121.5** The instance profile page's Add picker (`InstanceProfilePage.tsx`, the one model profile picker filtered
  by engine; `Instances.tsx` and `InstanceProfiles.tsx` read no model profile engine) uses `engines`: it lists the
  profiles whose `engines` holds the instance profile's engine, so a profile with `engines: []` is in no picker; the Strata
  instance profile's Add form lists, in its second `optgroup` (the prepare, brief 99), only llama.cpp profiles with no
  Strata form (one with a Strata form is already in the first group).

## 3. NB8b: the page, its parts and the save

- **MP121.6** The page reads `GET /api/profiles/model/{id}/document` (contract). Order: back link, `h1` + pencil,
  the Engines row (NB8c, only under D2), Used by (unchanged), then the parts. Each part is a `section` named by its
  `h2` (`aria-labelledby`): **Every engine** (`model-profile-part-shared`, intro `model-profile-part-shared-intro`),
  then **llama.cpp** when `forms["llama.cpp"]` is not null, then **Strata** when `forms.strata` is not null, each
  engine `h2` its `engine-name-<id>`. Under D2's single-engine case no `h2` is drawn and the cards follow each other.
  The summary line and the visually hidden `h2` "Model profile settings" are gone.
- **MP121.7** **Every engine** holds the Tags card (unchanged, its own route) and the card **Sampling and reasoning**
  (`model-sampling-card`, open by default), rows in this order, each a `DefaultBoxField` (box `option-default`, ticked =
  key absent, the absent text `model-sampling-default` "each engine's default"): Temperature (`temperature`), Top-k
  (`top-k`, whole number), Top-p (`top-p`), Min-p (`min-p`), Presence penalty (`presence-penalty`), Repetition penalty
  (`repetition-penalty`), then Reasoning effort (`reasoning-effort`, a select of today's llama.cpp levels `minimal` to
  `max`; a stored value outside them is kept as one more option showing the value itself, so a Strata word is never lost).
  Labels and hints in section 6. A refusal keyed to one of them (`part` `model`) shows under its row with focus and
  `aria-invalid` ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).
- **MP121.8** **llama.cpp** draws today's llama.cpp cards from `forms["llama.cpp"].values`, without the rows of
  `temp`, `top-k`, `top-p`, `min-p`, `presence-penalty`, `repeat-penalty`, `reasoning-effort` (the Sampling overrides card
  is gone; Backend sampling is the Advanced card's last row; Chat / reasoning loses its Reasoning effort row); the jump
  rail lists the remaining cards. `projectUrl` and `origin` come from the form. The Origin row stays in
  the page head after Used by, always visible (briefs 48.34 and 93 stand; coordinator, 2026-12-22). The notice about an architecture the
  installed llama.cpp does not know (brief 116, anchored on the summary line until now) is the part's first element,
  above its first card; with one engine it stays above the page's first llama.cpp card (coordinator, 2026-12-22).
- **MP121.9** **Strata** draws the Model files and Speculation cards from `forms.strata.values` (98c's tables, rows
  unchanged); the Sampling and reasoning card of 98c is gone. An engine with `available: false` keeps today's
  unavailable rule inside its part only (one Notice, its fields disabled); the other parts stay editable.
- **MP121.10** Save sends `PUT /api/profiles/model/{id}/document` with the read's `revision`, `values` the changed
  neutral keys and `forms` only the engines with changed keys (each `null` for a row put back to default, the llama.cpp
  rule); nothing changed is not sent. 200: the new revision is the base, "Saved." or the restart line as today. 409:
  brief 41 (read again, keep the edits). 422: the error under the row the answer's `part` and `field` name (a key such as
  `mmproj` exists in both forms: `part` decides); when the answer's `saved` is not empty, the page also reads the
  document again and makes it the base, keeping the user's edits on top (so a part already written stops counting as
  changed), the error and focus staying.
- **MP121.11** A profile with `forms` both null shows the Notice `model-profile-no-engine-notice` above the cards, the
  Sampling card read-only, the Tags card working, and no Save bar (the list's minus deletes it).

- **MP121.10b** (coordinator, 2026-12-22, from the review) What the page does for the llama.cpp keys it does for the Strata
  ones: after a 409 a Strata key both sides changed gets brief 41's clash line under its row and in the bar; Expand all
  and Collapse all act on every card of every part; a re-read that adopts a new `revision` refreshes every form's base.
  An unavailable engine's form is never checked by a save, so its stored values cannot block the other parts. A part does
  not remount when the engines' list arrives: typed text and focus stay.

### NB8b rework (designer, 2026-12-22, from the browser review; `build/ux-review/121b*.js`)

- **MP121.18** A focus the page moves to a Strata row (the clash of a 409, a refusal, a client check, Use this value)
  goes through `focusControl` (`fe/src/formFocus.ts`) as a llama.cpp row's does: the control, its clash line and its
  error stand above the Save bar at 1280 and 320 px
  ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).
- **MP121.19** A folded Strata card with changed rows says "N changed" in its heading (`ChangedCount`), as every
  llama.cpp card does.
- **MP121.20** The unknown-architecture notice (brief 116) stands `--space-3` above the Assets card, as the
  not-available notice does above its card; with no notice its empty status wrapper takes no space.
- **MP121.21** Where no part heading is drawn, a visually hidden `h2` `model-profile-settings-title` ("Model profile
  settings", in the file already) is the first element of the settings section, so the cards' `h3`s do not sit under Used
  by in the outline ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). It replaces the last sentence of MP121.6
  for that case; with parts drawn there is none.
- **MP121.22** When the page reads the document again by itself and a key the user has edited changed there, the Save bar
  shows the note of a 409, `save-rebased-clash`, naming every row whose clash line stands, in every part. No focus moves and
  no card opens; a refusal the bar or the delete's confirm shows stays. With no clash the read says nothing.
- **MP121.23** On a page with both forms the jump list ends with the Strata part's cards, Model files and Speculation, in
  page order; each entry opens its card and focuses its heading as the others do. A page with no llama.cpp form still
  draws no jump list.

## 4. NB8c: the engine actions

- **MP121.12** The **Engines row** (under D2 only), right under the `h1`: the visible label `model-profile-engines`
  "Engines", the fixed chips of MP121.2 (one per form, in a list named by that label), then, when today's
  `prepareOffered` holds (two engines, a llama.cpp form) and `forms.strata` is null, the button **Add to Strata**
  (`prepare-open-add`, `.secondary`, `plus` icon, `aria-expanded`/`aria-controls` as today's Prepare for Strata). One
  line at 1280 px: label, chips and button centres within 1 px of each other; `--space-2` between chips, `--space-3`
  before the button (principle 9); it wraps at 320 px with no sideways scroll.
- **MP121.13** Add to Strata opens today's prepare card (brief 99) in place under the row, **without the name field**
  (`prepare-name`, `prepare-name-hint` retired) and with the line `prepare-adds-form`; the body of `POST
  /api/strata/prepare` has no `name`. A done job re-reads the document (the existing `onReread`), so the Strata part
  appears and the button goes; focus stays where the Download panel leaves it today.
- **MP121.14** In each engine part, when both forms exist, the `h2` row holds **Remove from <engine>**
  (`model-profile-remove-form`, `.secondary`, `minus` icon, text visible), at the row's right end (a wrapping flex row), dropping
  under the heading only when the row has no room for both, vertically centred on the `h2` within 1 px when on one line. It is `aria-disabled="true"` with its reason as a
  Hint tip (brief 92) when the document's `shadows` hold one of that engine (`model-profile-remove-form-in-use`, the
  configurations' instance profiles named) or the page has unsaved edits (`model-profile-remove-form-unsaved`).
- **MP121.15** Pressing it opens the Confirm in place (DESIGN 5.2) under the row: question
  `model-profile-remove-form-question`, verb `model-profile-remove-form-verb` (`.primary.danger`), Cancel; focus on
  Cancel; Escape or Cancel closes and refocuses the opener. The verb sends `DELETE /api/profiles/model/{id}/forms/{engine}`;
  200 re-reads the document, says `model-profile-form-removed` in the page's status line (`role="status"`,
  [4.1.3](https://www.w3.org/TR/WCAG22/#status-messages)) and moves focus to `#page-heading`; 409
  `model-profile-assigned` shows `api-model-profile-form-assigned` in the confirm's alert; the other failures as the
  delete's.
- **MP121.16** The done row of a Strata prepare (`PrepareDone.tsx`) draws no copy offer when the row's `profile`
  equals its `source` (D6). The instance profile entry pages ask `GET .../model-info?engine=<the instance profile's
  engine>` and read the model's `mmproj` and draft from `forms["llama.cpp"].values` of the document.
- **MP121.17** NB8 retires, in the bff and the fe together: `GET` and `PUT /api/profiles/model/{id}` (the per-engine
  document and save), the list rows' `engine`, `engineAvailable` and `enabled`, and `name` in the prepare's body (400
  `downloads-malformed` from then on); the retired fe strings of section 6 leave `en_US.json`. The fe's row check (`isModelProfile`)
  stops requiring `engine` and `engineAvailable` in the same slice, or the list reads as failed once the bff drops them.
- **Rulings on NB8c** (coordinator, 2026-12-22). MP121.16: an instance profile entry reads its model's values from the
  form of its own engine, so a Strata entry reads the Strata form's `mmproj`, whatever other form the profile has.
  MP121.14: when both reasons apply, the one in use is shown. MP121.13: `prepare-adds-to` and `prepare-adds-to-none`
  stay beside `prepare-adds-form`; the Add form's prepare card loses the name field too. The create form's copy sources
  (`NewModelProfile.tsx`) are filtered by the row's `engines`.
  `prepare-custom` becomes "Strata has no known recipe for this fine-tune: it is prepared as a custom model." (the name
  field it pointed at is gone). A row without `engines` is malformed: the fallback to `engine` and `engineAvailable` goes.
  MP121.15, from the review: while any DELETE of this page is in flight no other opens; a removal that fails always shows
  its words, also when the user typed meanwhile (the verb is then disabled for the unsaved edits); a 404 whose re-read
  still finds the profile, without that form, says `model-profile-form-removed`, since the profile itself was not deleted.
  From the browser review (2026-12-22): the llama.cpp part cannot be added back from the page, so its confirm says it,
  `model-profile-remove-form-question-llama`: "Remove {0} from {1}? Its {1} settings are deleted and cannot be added back
  to this profile; the shared settings and the other engine's stay. Its files stay in the models folder." Strata's keeps
  `model-profile-remove-form-question`. The 504 of a form's removal has its own words, `model-profile-remove-form-unknown`:
  "Not confirmed: the manager did not answer in time. If {0} is still on {1}, its part is still shown below." The three
  buttons with an icon take `icon-button-gap`; the Engines row has `column-gap` and `margin-bottom` `--space-3`, and no
  margin on its button.

## 5. Keyboard, focus order, screen reader

Tab order on a two-form page: back link, the name's pencil, the Engines row's chips take no Tab stop (fixed, no button;
their full name is the text), Add to Strata when drawn, Used by links, Expand/Collapse all, then per part the Remove
button and the part's cards in page order, the Save bar last ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). The
`h2` per part gives heading navigation three stops (Every engine, llama.cpp, Strata) ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
Each Remove button's name is its visible text, "Remove from Strata" ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
A disabled Remove keeps focus and its reason reaches the screen reader through the Hint's `aria-describedby`.
Target size: every button 40 px high ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)). The focused field
stays above the Save bar ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum), the existing scroll padding).
Text contrast of the muted "not available" chip and "No engine": `--muted` on `--surface`, as today's muted lines
([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum)).

## 6. Strings (`fe/src/strings/en_US.json`)

New:

| Key | English |
| --- | --- |
| `model-profiles-column-engines` | Engines |
| `model-profiles-no-engine` | No engine |
| `model-profiles-delete-question-both` | Delete the model profile {0}? It is on llama.cpp and Strata: its shared settings and the settings of both engines are removed. This cannot be undone. |
| `model-profile-engines` | Engines |
| `model-profile-part-shared` | Every engine |
| `model-profile-part-shared-intro` | These settings apply on every engine the profile is on. A client that sends its own value in a request overrides them. |
| `model-sampling-card` | Sampling and reasoning |
| `model-sampling-default` | each engine's default |
| `model-sampling-temperature` | Temperature |
| `model-sampling-temperature-hint` | How adventurous the output is. Lower = more predictable, higher = more creative.\nDefault: llama.cpp takes the model file's own value, else 0.80; Strata the model card's value for the model family.\nStrata takes 0 or more.\nKey: temperature (llama.cpp's flag --temp) |
| `model-sampling-top-k` | Top-k |
| `model-sampling-top-k-hint` | Considers only the K likeliest next tokens.\nDefault: llama.cpp takes the model file's own value, else 40; Strata the model card's value.\nStrata takes 1 to 64; on llama.cpp 0 = off.\nKey: top-k |
| `model-sampling-top-p` | Top-p |
| `model-sampling-top-p-hint` | Considers only the smallest set of likely tokens whose probabilities add up to P (such as 0.95).\nDefault: llama.cpp takes the model file's own value, else 0.95; Strata the model card's value.\nStrata takes above 0 to 1.\nKey: top-p |
| `model-sampling-min-p` | Min-p |
| `model-sampling-min-p-hint` | Drops tokens less likely than this fraction of the likeliest one.\nDefault: llama.cpp takes the model file's own value, else 0.05; Strata the model card's value, else 0.\nStrata takes 0 to 1.\nKey: min-p |
| `model-sampling-presence` | Presence penalty |
| `model-sampling-presence-hint` | Positive values discourage any token already seen, pushing toward new topics.\nDefault: 0.0, off, on both engines unless Strata's model card names one.\nStrata takes 0 or more.\nKey: presence-penalty |
| `model-sampling-repetition` | Repetition penalty |
| `model-sampling-repetition-hint` | Above 1 discourages repeating recent tokens (such as 1.1).\nDefault: llama.cpp takes the model file's own value, else 1.0, off; Strata the model card's value, else 1.\nStrata takes above 0.\nKey: repetition-penalty (llama.cpp's flag --repeat-penalty) |
| `model-sampling-effort` | Reasoning effort |
| `model-sampling-effort-hint` | How hard the chat template asks the model to think: a level handed to the template, neither an on/off switch nor a token limit.\nDefault: the template's own behaviour.\nOnly some templates read it; the others ignore it silently.\nKey: reasoning-effort |
| `model-profile-no-engine-notice` | This model profile has no engine's settings, so no instance can serve it. Delete it from the Model profiles list. |
| `prepare-open-add` | Add to Strata |
| `prepare-adds-form` | When it is ready, {0} can be served by Strata too, under the same name. |
| `model-profile-remove-form` | Remove from {0} |
| `model-profile-remove-form-in-use` | Configurations in {0} serve it on this engine: remove them there first. |
| `model-profile-remove-form-unsaved` | Save or discard your changes first. |
| `model-profile-remove-form-question` | Remove {0} from {1}? Its {1} settings are deleted; the shared settings and the other engine's stay. Its files stay in the models folder. |
| `model-profile-remove-form-verb` | Remove |
| `model-profile-form-removed` | {0} was removed from {1}. |
| `api-model-profile-form-assigned` | {0} has configurations in {1} on this engine, so it cannot be removed from it. Remove each configuration from its instance profile first. |
| `api-strata-form-exists` | {0} is already on Strata. |
| `api-model-profile-neutral-in-form` | {0} is a shared setting: set it under Every engine. |
| `api-model-profile-neutral-name` | {0} is now called {1}. |
| `api-model-profile-engine-key` | {0} is an engine's own setting, not a shared one. |

Retired (MP121.17): `model-profiles-column-engine`, `model-profile-summary`, `model-profile-summary-no-model`,
`model-profile-summary-strata-pack`, `-strata-native`, `-strata-none`, `model-profile-sampling-overrides`,
`model-profile-temperature`, `model-profile-temperature-hint` and the llama.cpp top-k, top-p, min-p, repeat-penalty,
presence-penalty and reasoning-effort label and hint keys, `strata-model-sampling`, `strata-model-sampling-hint`,
`strata-model-temperature`, `-top-p`, `-top-k`, `-min-p`, `-presence`, `-repetition`, `strata-model-effort`,
`-effort-placeholder`, `-effort-hint`, `prepare-open`, `prepare-name`, `prepare-name-hint`. The tester greps
`fe/src` for each before removing it: a key another page still asks stays.

## 7. UX check (`fe/ux/check.js`) and the stub

The stub (`fe/ux/stub.py`) gains the NB7 routes: `GET`/`PUT /api/profiles/model/{id}/document` and `DELETE
/api/profiles/model/{id}/forms/{engine}`, and `engines` on the list rows; a state `twoforms=one` adds the profile
`swift` (id `5e1a6831`, name `Swift-Qwen4`) with both forms and a Strata Shadow when `twoforms=used`. The existing
model profile states (`Qwen3-27B`, `strata-a`, `model-profile-strata`, `-strata-empty-pack`) move to the document route
unchanged in their expects but for the Sampling card's new place.

| State | Set | Expect and probe |
| --- | --- | --- |
| `model-profiles-engines` | `engines=two&twoforms=one` | `#/profiles/model`: one row `Swift-Qwen4` whose Engines list holds `llama.cpp` and `Strata` (MP121.1, .2); probe: no `th` with the text "Engine"; chips' centres within 1 px; at 320 the name cell's muted line reads `llama.cpp, Strata` and every delete button's right edge is inside the table's scroll box (`.table-scroll` `scrollWidth` = `clientWidth`). Selectors read a chip's text through its span (`li:has(> span:text-is("Strata"))`): `li:text-is` never matches |
| `model-profiles-engines-one` | `engines=two&stratamodels=one` | llama.cpp-only rows: each Engines cell one chip `llama.cpp`; the installed `strata-a` row reads `Strata`, never `strata` (MP121.2) |
| `model-profile-two-forms` | `engines=two&twoforms=one` | `#/profiles/model/5e1a6831`: `h2` Every engine, llama.cpp, Strata in that order; card Sampling and reasoning in Every engine; no card "Sampling overrides"; buttons "Remove from llama.cpp" and "Remove from Strata" (MP121.6 to .9, .14); probe: each Remove's centre y within 1 px of its `h2`'s at 1280, its right edge at the part's right edge within 1 px |
| `model-profile-engines-row` | `engines=two` | `#/profiles/model/Qwen3-27B`: label Engines, one chip llama.cpp, button Add to Strata; no Remove button; no `h2` Strata (MP121.12, .14); probe: label, chip and button centres within 1 px; gap chip to button 12 px (`--space-3`) |
| `model-profile-one-engine` | (default, one engine) | `#/profiles/model/Qwen3-27B`: no label Engines, no `h2` Every engine; the second card is Sampling and reasoning (MP121.6, D2) |
| `model-profile-add-strata` | `engines=two` | click Add to Strata, then the prepare card; gone: the field named "Name of the Strata model profile"; the text of `prepare-adds-form` (MP121.13) |
| `model-profile-remove-confirm` | `engines=two&twoforms=one` | click Remove from Strata, then the group with `model-profile-remove-form-question` and the verb Remove (MP121.15) |
| `model-profile-remove-in-use` | `engines=two&twoforms=used` | Remove from Strata `aria-disabled="true"`, its Hint tip text present (MP121.14) |
| `model-profile-no-engine` | `engines=two&twoforms=none` | the Notice `model-profile-no-engine-notice`; no Save bar (MP121.11) |
| `model-profile-sampling-refused` | `engines=two&twoforms=one&dput=422` | edit Temperature, Save: the refusal under Temperature in Every engine, not in a form (MP121.10) |

Each state in the three browsers, 1280 and 320 px, light and dark, axe-core as every state. The text pass (200 % and
1.4.12) adds `model-profile-two-forms` and `model-profiles-engines` to its list.

Unit tests (Vitest) pin what the UX check cannot: the PUT body of MP121.10 (only changed parts, `null` for a cleared
row), the re-read on a 422 with `saved`, MP121.5's pickers, MP121.16's absent offer and the `?engine=` query.

## 8. Out of scope

Freeing the llama.cpp model file after a prepare on a migrated node (D6: needs a manager verb); an "Add to llama.cpp"
(no verb makes a llama.cpp form from a Strata one); a merge (D5); renaming a profile's id; the instance profile pages
(unchanged but for MP121.5 and .16); the create form (it still makes a profile on one engine: `POST
/api/profiles/model` is unchanged); macOS (no web UI).
