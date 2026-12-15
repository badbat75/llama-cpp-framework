# Brief 83: the hide-listed-models flag is gone, and the add form's select offers every named model (slice S22)

Criteria are numbered **83.n**; test names cite them so (`83.2`). The user, on the create form after the
S20b deploy: "la creazione del nuovo profilo ora è veramente confusionaria. tornerei allo stato precedente
questa change", then the scope: "dovevi solo togliere il filtro dei modelli già usati, ora non si capisce
nulla" (2026-12-15). The coordinator then grew the scope on the user's own ruling: "ripartire dallo stato
precedente alle modifiche fatte e devi permettere di selezionare nella lista model profile anche i model
profile già in uso. rimuovi Hide listed model profiles", and on which list the in-use model must be
selectable: "Entrambe le liste" (their example: Qwen4-35B-A3B-Q8_0, already used by another instance
profile). This is the corrected version of this brief's first draft, which kept S20a's block. The scope
now: the add form loses the flag and the block, its select offers every named model profile; the create
form's picker loses only the flag. This brief supersedes brief 82's whole S20a part (sections 1 to 7,
82.1 to 82.12: the block, its rows, the flag, its branches, its strings, its accessibility, its UX-check
state) and the flag parts of brief 82's section 8 (82.13's flag step, 82.17, 82.21's flag tab stop, and
section 8's flag sentences and state-table rows). Everything else in brief 82 stays as pinned (the
picker's rows, selection, marks and carry errors: 82.14, 82.15, 82.16, 82.18, 82.19, 82.20, 82.22,
82.23). `PLAN.md` step 22. No em-dashes anywhere.

## 0. What exists

- The add form, `fe/src/InstanceProfilePage.tsx`: `hideListed` (927), reset in `resetAdd` (1018), the
  block (1463 to 1490): a bare `div` around `Check` id `${fieldId}-add-hide`, text
  `instance-profile-models-add-hide` (1467 to 1474), then `{!hideListed && ...}` around the lead `p`
  (`instance-profile-models-already`) and the `ul` of entry links (1475 to 1488); `listedNamed` (986)
  and `showListed` (987 to 988). `left` (966 to 970): the pool's ids minus the listed minus the unnamed
  (26.8, 28 V2b.3); `unnamedLeft` (973), `pickerUnread` (980). The 409 mapping (1084 to 1090):
  `instance-profile-model-listed` answers the words of `api-instance-profile-model-listed`, `field: ''`
  (the section's refusal line), `reread: true`.
- The create form, `fe/src/InstanceProfiles.tsx`: `carryHide` (667), `setCarryHide(false)` in the local
  check's flush (810) and in the 422 `carry` flush (937), the picker (1091 to 1149): `Check` id
  `${nameId}-carry-hide` (1093 to 1098), then `{!carryHide && ...}` around the lead `p`
  (`instance-profile-copy-carried`), the `ul.check-list` with its candidates and marks, and the
  `FieldError`. `pickerShown` (710): 82.13's condition (copy radio, source chosen, its row lists named
  models).
- The bff: `POST /api/profiles/instance/{id}/models` answers 409 `instance-profile-model-listed` for a
  model the profile lists (`crates/bff/README.md` line 205; the 422 sibling `no-model-profile-named`
  carries `field: "model"`, the 409 carries none). The stub mirrors it: its add refuses an already
  listed model with 409 and no args (`fe/ux/stub.py` 2611 to 2613); `default` lists Qwen3-27B
  (`INSTANCE_PROFILES`, 672 to 676) and the pool's four models are named (`MODEL_PROFILES`, 706 to 711).
- The strings: `instance-profile-models-add-hide` = `Hide listed model profiles`
  (`fe/src/strings/en_US.json` 144) and `instance-profile-models-already` =
  `Open a listed model to change its settings:` (143), copied in `fe/src/test/bff.ts` (311 to 313);
  `api-instance-profile-model-listed` = `This instance profile already lists {0}.` (208), copied at 211.
- The spacing rule `form > ul.check-list + .save-actions` (`fe/src/index.css` 3861) is keyed on the
  create form's picker list's place among the form's children, not on the flag or the add form's block:
  it survives untouched, and no CSS changes.
- The tests: `fe/src/InstanceProfiles2.test.tsx` 1063 pins the 409 as it reads today (the words on the
  section's line, the form open, the stale option gone and the add-none text after the re-read);
  `fe/src/InstanceProfiles82.test.tsx` pins the flag and the block (S20a);
  `fe/src/InstanceProfiles83.test.tsx` pins the picker and the flag's `carryHide` helper.

## 1. The design

The add form goes back to before S20a, and its select grows past it: the flag's control, its state and
its conditional wrapper go, and with them the block, the lead and the list of links, so the form is the
select, the radios, CopyField and the buttons of before S20a. The select lists every named model profile
of the node in the pool's order, the ones the profile lists already included: `left` drops its
`!listed.includes(id)` filter and keeps the named filter and the pool's order; the option's text is the
name (`nameOfModel`), the value the id, the choose option first as today. The names-failed and add-none
branches keep today's rules (28 V2b.3, 26.8) and their texts, and the radios, CopyField and the buttons
gate on `left.length > 0` as today, so a profile that lists every named model still shows the choice:
the user's ruling wants the listed ones selectable, and a duplicate add is the manager's existing
refusal, 409 `instance-profile-model-listed` (README line 205), shown as today (the words on the
section's refusal line, the form open with its choice, the record read again). No new wire work, no new
keys. In the create form only the flag goes: the lead, the candidates and the marks render whenever the
picker shows, as this brief's first draft set. Nothing new is added: no component, class, token, CSS
rule or string.

## 2. States

| State | What shows |
|---|---|
| add form, pool answered, a named model exists | the field with the select (every named model, the listed ones included), the radios and CopyField when pairs exist, the buttons: no flag, no block |
| add form, nothing named | today's add-none text and Models link (26.8): no flag, no block |
| add form, names-failed | today's names-failed line (28 V2b.3): no flag, no block |
| add form, pool loading or failed | today's LoadingText, or the failure with Sign in |
| add, a listed model chosen and added | the 409's words on the section's refusal line, the form open with its choice, the select still offering it, the record read again |
| create form, picker shown (`pickerShown`) | CopyField, the lead, the checked candidates with their marks: no flag |
| create form, picker not shown | the form as today (82.20 stays) |

## 3. Acceptance criteria

1. **83.1 The add form's flag is gone.** In every branch of the open form (select, add-none,
   names-failed) no element carries the id `${fieldId}-add-hide` and no text `Hide listed model profiles`
   renders; the `hideListed` state and its `resetAdd` reset are gone; the form's reads are the requests of
   today and nothing more.
2. **83.2 The add form is back to before S20a and its select offers every named model.** No flag (83.1)
   and no block in any branch: no `p` with `instance-profile-models-already`, no `ul` of entry links, the
   bare `div`, the `Check` and the `showListed`/`listedNamed` conditions gone. The select lists every
   named model profile of the node in the pool's order, the listed ones included: `left` keeps the named
   filter and the pool's order and drops the `!listed.includes(id)` filter; the choose option stays
   first, the option's text the name, the value the id. The radios, CopyField and the buttons gate on
   `left.length > 0` as today, so a profile that lists every named model still shows the choice. A
   duplicate add answers the manager's existing refusal, 409 `instance-profile-model-listed` (README line
   205: the 409 for one the profile lists, no `field` beside the 422 sibling's `field: "model"`): no new
   wire work, no new keys; the page's handling stays as today (the words on the section's refusal line,
   the form open with its choice, the record read again) and the select still offers the listed model.
   The names-failed and add-none branches keep today's rules (28 V2b.3, 26.8) and texts.
3. **83.3 The create form's flag is gone.** In the picker no element carries the id `${nameId}-carry-hide`
   and no text `Hide listed model profiles` renders; the `carryHide` state and its resets (810, 937) are
   gone.
4. **83.4 The picker's list renders when it shows.** Whenever `pickerShown` holds, the `p` with
   `instance-profile-copy-carried`, the `ul.check-list` (role list) with one checked `li` per candidate in
   the source's file order, and the marks are in the DOM below the CopyField. The pick keeps 82.14 (all
   checked when the picker shows, reset on a source change) and the wire keeps 82.15 (`carry` absent while
   every candidate is checked, the checked ids once any is unchecked, `{name, from}` otherwise).
5. **83.5 The marks keep 82.16.** `span.muted` "In use by" plus one link per user of the model (pool
   order, the source minus), named by the profile's name with the `name-unread` fallback, `href`
   `instanceProfileHref(id)`; the one `GET /api/profiles/model` when the copy radio is first checked; no
   mark and no line on a failure, a malformed body or a 401/403.
6. **83.6 The carry errors keep 82.18 and 82.19.** With every candidate unchecked, Create answers
   `field-error-choose` (FieldError id `${nameId}-carry-error`) under the `ul`, the focus on the picker's
   first checkbox, nothing sent; a 422 `{key, field: "carry"}` shows its words under the `ul`, focuses the
   first checkbox, the pick kept. The flush that puts the words in the DOM before the focus lands stays;
   the flag bring-down calls go with the flag.
7. **83.7 The two strings are gone.** `instance-profile-models-add-hide` and
   `instance-profile-models-already` leave `fe/src/strings/en_US.json` and their copies in
   `fe/src/test/bff.ts`; no other key changes; no key is left unused; `instance-profile-copy-carried`,
   `instance-profile-copy-in-use`, `field-error-choose` and `api-instance-profile-model-listed` stay with
   their texts.
8. **83.8 Accessibility and reflow keep what remains.** The create form's lead precedes its list and the
   list is announced as a list with its count
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)); checkboxes and the marks' links are
   named by their visible words
   ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name),
   [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the tab order is the select, the radios, Add,
   Cancel in the add form, the copy select, the checkboxes and their marks, Create, Cancel in the create
   form ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)): the add form loses the flag's stop and the
   block's links, the create form the flag's stop, no other order change. At 320 px no sideways scroll,
   the same at 320 px with 200 % text
   ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow),
   [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).
9. **83.9 The UX check and the tests follow.** The two states of section 4 pass in Chromium, Firefox and
   WebKit at 1280 and 320 px, light and dark, axe clean; the tests that pinned the flag and the block
   (`InstanceProfiles82.test.tsx`'s S20a assertions, `InstanceProfiles83.test.tsx`'s `carryHide` helper
   and its assertions) are rewritten to pin the flag's and the block's absence and the select's
   every-model list; `InstanceProfiles2.test.tsx`'s 26.8 review test is rewritten to pin the 409's words
   on the section's refusal line, the form open with its choice, the select still offering the listed
   model and the record read again; every other test in all three files, `NamesPagesV2b2.test.tsx` and
   `strings.test.ts` stays green.

## 4. The UX check (`fe/ux/check.js`, edited by the designer in this slice)

- `instance-profiles-new-carry`: the `wait` on the flag's label (`label.check:has-text(...)`) is gone;
  the create opener, the copy radio, the source `script`, the lead's wait, the candidate checkbox's wait
  and the in-use mark's wait stay.
- `instance-profile-add-listed`: rewritten to prove what remains, keeping its value (the `default`
  profile lists Qwen3-27B, the stub's pool names it): the open, a `script` step setting the select to
  `Qwen3-27B` (the carry state's way, the prototype's value setter and a bubbling change), the Add click
  and a `wait` on the refusal's words (`api-instance-profile-model-listed` up to its `{0}`: the stub
  answers the 409 with no args and `t` leaves a placeholder with no value). The state proves the select
  offers the listed model: with no such option the set leaves the choice empty, Add answers
  `field-error-choose` instead and the wait fails. The comment loses the block's mention.

## 5. Out of scope

The wire, the CLI and every carry behaviour (82.14 to 82.19); the create form's picker rows, lead and
marks (82.13, 82.16 keep); the names-failed and add-none rules and texts (28 V2b.3, 26.8); the 409's
rendering on the section's line (as today); `fe/DESIGN.md` (never named the flag or the block, brief 82's
ruling 3, so none is made here); any CSS (the spacing rule is keyed on the create form's picker list);
brief 82's other criteria; `PLAN.md` step 21's check.js hardening (the designer owns that separately,
pending; this slice touches only the two states above).

## Questions for the user

1. The fix brief's parenthetical "(409, the field marked: `crates/bff/README.md` names the shape)" reads
   against the source it names: the README's line 205 gives the 409 no `field` (the 422 sibling carries
   `field: "model"`), and the page maps the 409 to the section's refusal line (`field: ''`, 1084 to
   1090), as before S20a and as the user's "ripartire dallo stato precedente" asks. 83.2 keeps that
   rendering. If the coordinator wants the refusal under the select (the field marked and focused) that
   is a change to the 409's mapping and to the 26.8 review test's assertions, so it is not in this slice
   without a ruling.