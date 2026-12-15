# Brief 84: the duplicate add names the model, and the listed options say so (slice S25)

Criteria are numbered **84.n**; test names cite them so (`84.3`). The user's screenshot of the
live node (2026-12-15, profile "llm"): the add form open, the listed Qwen4-35B-A3B-Q8_0 chosen,
Add pressed, and the section's refusal line answering "This instance profile already lists
8af019de." `PLAN.md` step 25. Two changes, both the coordinator's ruling from that screenshot:
the refusal names the model by its NAME (the names store's `nameOf('model', id)`, the id as the
fallback when the names store failed or lacks it), and the add form's select marks its
already-listed options with a "(listed)" suffix reusing the UI's own word, the model staying
selectable and the add still answering the 409 (the ruling of record, brief 83.2). Brief 83 stays
except the two rules it pinned that this brief amends: 83.2's "the option's text is the name"
(gains the suffix) and "the page's handling stays as today" (the words' `{0}` now comes from the
page, not the reply's args). `PLAN.md` step 23's advice 1 (the add-none text) is not this slice.
No em-dashes anywhere.

## 0. What exists

- **The wire, and the bug in the screenshot.** The manager answers the duplicate add with
  `two_value_refusal("instance-profile-model-listed", profile, model)`
  (`crates/manager/src/manager/service.rs` 4511-4515, 8833-8838): args are
  `[<instance profile id>, <model profile id>]`. The bff forwards every value as `args`
  (`crates/bff/src/instance_pool.rs` `refused_of` 1241-1263, `status_of` 1370-1376, `reply`
  1393-1399); its route test fixtures the two values and asserts only the key and status
  (`crates/bff/tests/instance_profile_routes.rs` 2140-2150). The page fills `{0}` positionally
  from the reply (`fe/src/InstanceProfilePage.tsx` 1070-1076: `words: (args) =>
  t('api-instance-profile-model-listed', ...args)`, with `refusalArgs` 175-176), so `{0}` is
  `args[0]`, the profile's own id: the screenshot's "8af019de" is the page's profile (its h1 is
  the profile's name, 428-430 and 495-497; the user names it "llm"), not the model. The
  coordinator's record ("its {0} the raw id", read as the model's) is corrected here: naming the
  model means naming it from the model, not from `args[0]`.
- The add form's select (`InstanceProfilePage.tsx`): `listed` (960), `left` (963-966, the pool's
  named ids in the pool's order, the listed included since 83), `nameOfModel` (976) via `refName`
  (332-335: `''` while the first names read is awaited, `name-unread` when the read gave none),
  the options (1427-1431): `<option value={id}>{nameOfModel(id)}</option>`, the choose option
  first (1424-1426). The 409's mapping (1070-1076): `field: ''` (the section's refusal line, an
  alert `p`), `reread: true`. `model` is the chosen id in `add`'s closure (1051). The page
  already fills words from itself where the reply must not be read: `no-instance-profile-model`
  (1093-1096, the kept pair's name, never the reply's args) and the add's success status (1105,
  `nameOfModel(model)`).
- The names store (`fe/src/names.ts` 187-195): `nameOf(pool, id)` is `names?.[pool][id] ?? null`,
  null while the read failed or the map lacks the id.
- The strings: `api-instance-profile-model-listed` = `This instance profile already lists {0}.`
  (`fe/src/strings/en_US.json` 206), mirrored in `fe/src/test/bff.ts` 211-212; `t` leaves a
  placeholder with no value (`fe/src/strings.ts` 11-17). The add-* family sits at
  `en_US.json` 124-129. The GUI's twin names two values
  (`crates/core/strings/cli.toml` 437: `{0}` the profile, `{1}` the model); the fe's one-value
  text is the page's own wording since IP6b, and stays.
- The stubs, both off the wire: `fe/ux/stub.py` answers the duplicate add 409 with `args: []`
  (2610-2613), `default` lists `Qwen3-27B` (673) and the pool names every model by its own id
  (706-711, 1803-1820); the fe test stub's 26.8 review test answers `args: ['gemma-3-12b-it']`
  (`fe/src/InstanceProfiles2.test.tsx` 1074-1078), one value, and the fixture names models by
  their own id (`fe/src/test/bff.ts` 2576-2596).
- The UX check: the state `instance-profile-add-listed` (`fe/ux/check.js` 1287-1328) and
  `MODEL_LISTED` (171-175), the prefix before `{0}`. Measured 2026-12-15
  (`build/ux-review/s25-option-text.js`): `select:has-text("...")` matches an option's text
  through the select's textContent and times out without it; an `option:` selector never matches
  (hidden, and `then`/`wait` wait visible).

## 1. The design

Two changes, no wire work. **(1)** The 409's words fill `{0}` from the page: the mapping's
`words` ignores the reply's args and answers
`t('api-instance-profile-model-listed', names.nameOf('model', model) ?? model)`, `model` the id
the form sent (1051). The names store resolves the id to the name; when it failed (its `names` is
null) or lacks the id, the raw model id is the fallback, never `name-unread`, never `args[0]`
(the profile's id), never empty. The page decides this, not the bff: the bff holds no names (the
names come from `GET /api/profiles/names` the page reads) and the page resolves every model name
it shows (options, rows, the marks); the precedent is `no-instance-profile-model` (1093-1096).
The rest of the mapping is untouched: `field: ''`, `reread: true`, the words on the section's
refusal line, no field marked, the form open with its choice, the record read again (83.2).
**(2)** The option's text of a listed model gains the suffix: `nameOfModel(id)` plus one space
plus `t('instance-profile-models-add-listed')`, whose text is `(listed)`, the UI's own word
(`instance-profile-models-add-none`: "already listed"); the space joins in the code as the pair
option's ` · ` does (994). The value stays the id, the order stays the pool's (`left` is
untouched), the listed options stay selectable (no `disabled`: the ruling of record keeps the 409
reachable), and a duplicate add still answers it. The suffix is option text only: no CSS, no new
component or class. One new string key, none leaves.

## 2. States

| State | What shows |
|---|---|
| add form open, pool answered, a named model exists | the select: every named model in the pool's order, a listed one reading `Name (listed)`, an unlisted one `Name`; all selectable, the choose option first and unsuffixed |
| add of a listed model (defaults or copy radio) | the 409: `This instance profile already lists <Name>.` on the section's refusal line (`role="alert"`), `<Name>` the names store's name of the model sent, no field marked, the form open with its choice, the option still suffixed, the record read again |
| the same, the names store failed or lacks the name | the same line with the model's raw id in `{0}` |
| add-none, names-failed, pool loading or failed | unchanged (26.8, 28 V2b.3, 83) |
| create form | unchanged: no suffix in its picker (82, 83 keep) |

## 3. Acceptance criteria

1. **84.1 The 409's words name the model, resolved by the page.** The mapping's `words` ignores
   the reply's args and fills `api-instance-profile-model-listed`'s `{0}` with
   `names.nameOf('model', model) ?? model`, `model` the id the form sent (1051). Not `...args`:
   the wire's args are `[<profile id>, <model id>]` (section 0), so `args[0]` is the page's own
   profile, the screenshot's "8af019de". The rest of the mapping is unchanged (83.2): `field: ''`,
   `reread: true`, the words on the section's refusal line, no field marked, the form open with
   its choice, the select still offering the model, the record read again. The bff and the
   manager answer as today; no new wire work, no key change.
2. **84.2 The fallback is the model's raw id.** When the names store failed (its `names` is null,
   so `nameOf` answers null) or its map lacks the id, `{0}` is the raw model id: not
   `name-unread`, not the profile's id, not the empty string (84.1's `?? model`).
3. **84.3 The listed options carry the suffix.** In the add form's select, every option whose id
   the profile lists (`listed`, 960) reads the option's name plus one space plus
   `t('instance-profile-models-add-listed')` (`(listed)`); the value stays the id; the choose
   option stays first and unsuffixed; the order stays the pool's (`left` untouched, 963-966). The
   listed options stay selectable: no `disabled`, no `aria-disabled` on any option, and Add still
   POSTs and the 409 still answers (the ruling of record). An unlisted option reads its name
   alone, as today. The create form's picker gains no suffix (82, 83 keep).
4. **84.4 The new key, and nothing leaves.** `instance-profile-models-add-listed` = `(listed)`
   arrives in `fe/src/strings/en_US.json` in the add-* family (124-129) and in its mirror in
   `fe/src/test/bff.ts`; `api-instance-profile-model-listed` keeps
   `This instance profile already lists {0}.` (en_US.json 206) and its mirror (bff.ts 211-212);
   no key leaves; no key is left unused (`strings.test.ts`, `App.test.tsx`'s `1a strings`).
5. **84.5 Everything else keeps.** The radios, CopyField and buttons gate on `left.length > 0`
   (83.2); the add-none and names-failed branches and texts (26.8, 28 V2b.3, 83); the copy
   source's refusals (81, 1089-1097); no CSS change: the suffix is option text and the select
   keeps its place in the wrapping field row (`index.css` 2561-2572, `min-width: 0`).
6. **84.6 Accessibility.** The suffixed option's name is its visible text, so the accessible name
   carries the state and matches the words a sighted user reads
   ([4.1.2 Name, Role, Value](https://www.w3.org/TR/WCAG22/#name-role-value),
   [2.5.3 Label in Name](https://www.w3.org/TR/WCAG22/#label-in-name),
   [1.3.1 Info and Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships): the
   state in words, never in position or colour alone). The refusal's words stay on the section's
   `role="alert"` line, announced when it appears and naming the model
   ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages),
   [3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification)). The
   keyboard is unchanged: the suffix adds no stop, the order is 83.8's
   ([2.4.3 Focus Order](https://www.w3.org/TR/WCAG22/#focus-order)). At 320 px and at 320 px with
   200 % text, no sideways scroll
   ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow),
   [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text)): the select shrinks in its
   wrapping row as today.
7. **84.7 The tests pin the name, the fallback and the wire.**
   `InstanceProfiles2.test.tsx`'s 26.8 review test (1063) is rewritten: its 409 answers the
   wire's shape `args: [<profile id>, <model id>]` (today's single-value
   `args: ['gemma-3-12b-it']`, 1074-1078, is not the wire), the fixture names a model
   differently from its id, and the sentence on the section's refusal line is
   `en('api-instance-profile-model-listed', <that name>)` with neither id in it; a second test
   pins the fallback (the names read failed, or the store lacks the id: the sentence carries the
   raw model id, and no `name-unread`); the add form's options are pinned with their text: the
   listed one reads `<name> (listed)`, its value the id, the pool's order (the 916 test's values
   pin stays, its select text now carries the suffix on the listed model). `strings.test.ts`,
   `UxCheckKeys.test.ts`, `InstanceProfiles82.test.tsx` and `InstanceProfiles83.test.tsx` stay
   green.
8. **84.8 The UX check state follows** (section 4): it passes in Chromium, Firefox and WebKit at
   1280 and 320 px, light and dark, axe clean, and its two waits fail when the suffix or the
   name is missing.

## 4. The UX check (`fe/ux/check.js`, edited by the designer in this slice)

- `MODEL_LISTED` (171-175) becomes the whole sentence with the name:
  `S['api-instance-profile-model-listed'].replace('{0}', 'Qwen3-27B')`, the stub's listed model
  (the pool names it by its id). Its comment says so, as 177-180's `IP_ADD` does for an absent
  key: absent from the strings file the marker reads "undefined" and the state fails, as it asks.
  The state is its only reader (1325), so nothing else moves.
- `instance-profile-add-listed` (1287-1328): after `{ click: IP_ADD, then: 'main form select' }`
  a new `wait` pins the suffixed option:
  ``main form select[id$="-add-control"]:has-text("Qwen3-27B ${S['instance-profile-models-add-listed']}")``
  (measured: `:has-text` on the select sees the option's text and times out without it; an
  `option:` selector never matches, hidden, so it is not used). The script step, the Add click
  and the refusal wait stay; the refusal wait now reads the whole sentence, which the stub's
  args-less 409 still renders with the name because the page no longer reads the args (84.1).
  The comment records the two proofs: the suffix before the choice, the name in the refusal.
- No other state changes: the office-based add states list nothing, so no option is suffixed
  there, and their waits keep their words.

## 5. Out of scope

The wire (bff, manager, `crates/bff/tests/instance_profile_routes.rs` 2150's key-only assertion,
a one-line args pin for a bff slice); `fe/ux/stub.py` (its args-less 409 stays: the page no
longer reads the args, so the state still proves the name); the create form's picker (82, 83);
the add-none text (PLAN step 23's advice 1, waiting the user's ruling); `fe/DESIGN.md` (the
hard limits keep it out of this slice; the guide owes two sentences after it: section 7's
"filled with `args` by position" gains the page-resolved-`{0}` case, as `no-instance-profile-model`
already is, and the select's option naming gains the "(listed)" suffix); `PLAN.md`; brief 83's
other criteria (83.1, 83.3 to 83.8 keep).

## Questions for the coordinator

1. Section 0's correction: the screenshot's id is the profile's own id, not the model's (the
   manager's args are `[profile, model]` and the page filled `{0}` with `args[0]`). 84.1 names
   the model from the id the form sent, which is the wire's `args[1]` and works with the stub's
   args-less answer. If you rule `{0}` must keep coming from the reply, it must read `args[1]`;
   say so and 84.1 changes its source, not its words.