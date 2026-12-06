# Brief 42: shorter draft list rows (DR) and editable N-gram drafters (NG)

Criteria are numbered **42 DR.n** and **42 NG.n**; test names cite them so (`42 DR.2`, `42 NG.4`).
Two slices, each of the tester's size: **DR** (section A, 6 criteria) and **NG** (section B, 12
criteria). They touch different code (`OptionalPicker.tsx` and the strings for DR; the Speculative card,
the save and one bff rule for NG) and can run in either order. Both build on 19c-Fb (brief 40 F.9 to
F.16, built in 98730b77). `PLAN.md` step 19, items DR and NG.

---

## A. DR: the draft list's model rows in the Quant list's words

User's choice (2026-12-06): the Draft picker's From the model's repo list shows each model row as
`Model: <tag>, <size>[, n parts]`, the words of the main picker's Quant list (`ModelSource.tsx`
`quantLabel`, 188, drawn at 991 to 1001), the file name only when two model rows share a tag; the list
stays every row, drafters first, then models smallest first, the main model's row disabled with its
muted reason (kept by the user).

### A.0 What exists (main at 98730b77)

- `draftListRows` (`fe/src/OptionalPicker.tsx` 168 to 198): drafter rows
  `t('draft-repo-drafter-row', KIND, file), <size>[, n parts][, llama.cpp's default]`; model rows
  `t('draft-repo-model-row', f.file), <size>[, n parts]`, the main one `disabled` with the muted note
  `, the main model, not a draft`. Model rows carry no default mark (only the paired drafter does).
- A model row's file is the repo path of its first shard, often 40 to 80 characters
  (`unsloth/.../Qwen3-27B-UD-Q4_K_XL-00001-of-00002.gguf`); its tag (`UD-Q4_K_XL`) is what the Quant
  list already shows for the same row, so the same quant reads differently in two lists one above the
  other.
- `hf-quant-default` is `llama.cpp's default` with an ordinary space: in a narrow column the line can
  end at `llama.cpp's` and start the next with `default`.
- `draft-repo-unfiled` is drawn as `picker.draftLine` inside the radio fieldset and named in that
  fieldset's `aria-describedby` (`OptionalPicker.tsx` 755 to 790), while brief 40 section 5 says it is
  in the Repo file list's. The code is right (the line speaks of the saved choice, not of a row); the
  brief is amended to it (done in this change: brief 40 section 5).

### A.1 The design

1. **A model row's text** is `Model: <tag>, <size>[, n parts]`: `draft-repo-model-row` with `{0}`
   the row's `tag` as the listing gives it, then `, ` and `fileSize(size)`, then
   `, <model-file-parts>` when `shards > 1`. No `llama.cpp's default` on a model row (the mark means
   "the drafter llama.cpp pairs", which a model row never is).
2. **A shared tag**: when two or more model rows of the list have the same tag, compared without case
   (as `ModelSource.tsx` 580 compares tags), each of those rows reads `Model: <tag> (<file>), <size>...`
   (`draft-repo-model-row-file`). A row whose tag is empty reads `Model: <file>, ...`
   (`draft-repo-model-row` with the file). Rows with a unique tag never show the file.
3. **Unchanged**: drafter rows (`<KIND> drafter: <file>, ...`, the default mark on the paired one), the
   order (drafters in the listing's order, then model rows by size ascending, equal sizes in the
   listing's order), the main row disabled with `, the main model, not a draft` muted after its text,
   the row keys (still the `file`, which the save sends as `model-draft`: only the words change).
4. **No-break space** in `hf-quant-default`: `llama.cpp's default` (U+00A0 between the two
   words), so the mark wraps as one unit in all three lists that use it (quants, projector rows,
   drafter rows). The comma and space before it stay ordinary, so the line may still break before the
   mark.
5. **Group sub-labels (Drafters / Models), my earlier advice 3: not in DR.** With every row starting
   `<KIND> drafter:` or `Model:`, the prefix already tells the two kinds apart in words, and headings
   inside one radio group would split it into two groups for the arrow keys and add a pattern
   DESIGN.md does not have. Revisit only if a repo lists many drafters (none seen yet).

### A.2 Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `draft-repo-model-row` (same text, new argument) | `Model: {0}` ({0} the tag; the file only when the tag is empty) |
| `draft-repo-model-row-file` (new) | `Model: {0} ({1})` ({0} the tag, {1} the file) |
| `hf-quant-default` (changed) | `llama.cpp's default` with U+00A0 between the words (JSON `"llama.cpp's default"`) |

### A.3 Acceptance criteria (DR)

1. **42 DR.1 Model row words.** With a listing whose model rows have distinct tags, every model row
   of the Draft model Repo file list reads exactly `Model: <tag>, <size>` (plus `, <n> parts` for a
   split row); no model row contains its `file` or `llama.cpp's default`. Drafter rows read as 40 F.9.
2. **42 DR.2 Shared tags.** With two model rows tagged `Q4_K_M` and `q4_k_m` (different files) and a
   third tagged `Q8_0`, the first two read `Model: <tag> (<file>), <size>` and the third
   `Model: Q8_0, <size>`; a row with an empty tag reads `Model: <file>, <size>`.
3. **42 DR.3 Unchanged list.** Order (drafters, then models smallest first), the main row disabled with
   `, the main model, not a draft` muted, picking a model row still saves `model-draft` = its `file`
   and `spec-type` with `draft-simple` (40 F.11), and the From the model's repo default check (40 F.9)
   are as before.
4. **42 DR.4 No-break space.** `hf-quant-default` in `en_US.json` is `llama.cpp's` U+00A0 `default`
   (no U+0020 between them); the quant row, the projector row and the drafter row that carry the mark
   end with that exact text.
5. **42 DR.5 The unfiled line's description.** With a same-repo `hf-repo-draft` and no `model-draft`,
   `draft-repo-unfiled` is in the Draft model radio fieldset's `aria-describedby` (after
   `Changed, not saved.` when that is there) and in no Repo file fieldset's (brief 40 section 5 as
   amended).
6. **42 DR.6 Layout** (UX check, the draft list state of 40 F.16). At 320 px no sideways scroll; a row
   whose text wraps keeps it right of its radio; the muted main-row reason wraps under the row's text;
   `llama.cpp's default` never splits across two lines (its two words' boxes on one line in each
   engine); axe clean, light and dark.

### A.4 Accessibility (DR)

- The row text is the radio's name, so a screen reader hears `Model: Q4_K_M, 16.4 GiB, radio button,
  2 of 9`, the same words as the Quant list for that quant
  ([3.2.4 Consistent Identification](https://www.w3.org/TR/WCAG22/#consistent-identification)); the
  file stays heard where it is the only difference between two rows
  ([2.4.6 Headings and Labels](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
- A no-break space changes no name: assistive technologies read it as a space.
- 320 px without sideways scroll ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

### A.5 Out of scope (DR)

The drafter rows' words; group sub-labels (A.1.5); the projector list; the main picker's Quant list.

### A.6 Tests that change (DR)

`fe/src/SameRepo40b.test.tsx` 278 (`model(file)` becomes the tag form) and its 834 strings copy;
`fe/src/test/bff.ts` 903 (`hf-quant-default`'s copy gets U+00A0); any test matching
`llama.cpp's default` as a literal with a plain space (`fe/src/SameRepo40a.test.tsx` builds it from
the strings table: check); `fe/ux/stub.py` listing rows need two model rows sharing a tag for the UX
state.

---

## B. NG: N-gram drafters editable on the web

User (2026-12-06): "sono tutti disabilitati". The Speculative decoding card's four n-gram groups are
enabled only by `spec-type` entries, and nothing on the web (nor `pai`) writes those entries.

### B.0 What exists (main at 98730b77)

- **Assets card** (`fe/src/ModelProfilePage.tsx` 264 to 273, 2535, 2685): the rows Drafter and N-gram
  drafters are text (`specTypeDrafter`, `specTypeNgrams` at 199 to 211); the intro
  `model-profile-assets-read-only` says N-gram drafters cannot be changed here.
- **Speculative decoding card** (`fe/src/ModelProfileCards.tsx` 1047 to 1240): the group Draft model,
  then `ngram-mod`, `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`, each `enabledBy` its own entry,
  matched whole (`specGroupOn`, 1991), on `loaded` = the page's `gateValues` (`ModelProfilePage.tsx`
  1541), which already carries the draft picker's edited `spec-type` (40 F.12). An off group shows
  `model-profile-ngram-off` ("Used only when N-gram drafters (Assets) includes {0}.") as its first
  line: a pointer to a read-only row in another, collapsed card.
- **Fb's composition** (`OptionalPicker.tsx` 143 to 150, 453 to 471): `specWith(held, draft)` puts the
  draft entry first and keeps the n-gram entries after it in their order; it never adds or drops one.
- **Save**: `spec-type` is a web key (`crates/core/src/checks.rs` 429). The manager checks every entry
  against `SPEC_TYPES` (checks.rs 320, 1060, 1191: 422 `not-one-of` `[spec-type, value, allowed]`,
  field `spec-type`) on the whole section. The bff runs the repo draft check (an HF listing read)
  whenever the body touches `spec-type` (`crates/bff/src/model_profiles.rs` 1403 to 1406), even when
  only n-gram entries changed.
- **llama.cpp v1.1.1** (`common/speculative.cpp`, the project's clone): `--spec-type` is a comma list
  of `none`, `draft-*` and the five `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`, `ngram-mod`,
  `ngram-cache`; an unknown name throws `unknown speculative type` (line 2967), so the model fails to
  load; the speculators run in a fixed priority order, so the list's order does not matter
  (`crates/app/src/model_profiles.rs` 955 to 960, citing `common_speculative_init`).
- **`ngram-cache`**: no `--spec-ngram-cache-*` keys; its lookup files (`--lookup-cache-static`,
  `--lookup-cache-dynamic`) are deliberately not exposed (user, 2026-10-14: niche; ngram-cache "stays
  selectable as a spec type", on the context only, with no tuning group).
- **The retired configurator** (`fe/briefs/configurator-inventory.md` 117): N-gram drafters were four
  checkboxes in Assets (mod, simple, map-k, map-k4v), `ngram-cache` kept untouched. **`pai`** has no
  command for `spec-type` (it writes one only through `model-profile download --draft`).
- **Inert keys stay**: nothing calls `pai-app`'s `prune_unused_ngram_keys` (only its tests), so a
  group's `spec-ngram-*` keys stay in the file while its type is off, doing nothing. (Its doc comment
  at `model_profiles.rs` 254 says they are dropped on save: stale, for the docs agent.)

### B.1 The design

**Why in the Speculative card, not in Assets** (proposal; differs on purpose from the configurator):
the switch sits at the head of the group it switches, so the user who sees a disabled group switches
it on right there. In Assets it would be a control in a card that is closed by default, two cards
away from the fields it enables, joined by a note that sends the user back and forth. One place, one
step.

1. **An In use box at the head of each n-gram group.** Each of the four n-gram subgroups gets, as the
   first field inside its `role="group"` div, a checkbox field: the legend (label column) `In use`,
   the checkbox's own text `draft with <type>` (`model-profile-ngram-use-toggle`, the type a literal),
   the hint `model-profile-ngram-use-hint` under it. Checked while the type is an entry of
   `spec-type` as read (matched whole, as `specGroupOn`).
2. **A fifth group `ngram-cache`** after `ngram-map-k4v`, holding only its In use box, with its own
   hint `model-profile-ngram-cache-hint` (no settings, no cache files). Offered because llama.cpp
   runs it from the context with no files and the user kept it selectable (2026-10-14); its files stay
   out.
3. **The box enables its group at once.** The group's fields follow the box as edited, no save
   needed: `gateValues`' `spec-type` is the composed value of B.1.6, so `specGroupOn` reads it. The
   `model-profile-ngram-off` note is removed from the four groups: the unticked box right above the
   disabled fields says why. The Draft model group's note (`model-profile-draft-group-off`) stays.
   Ticking moves no focus and changes no field's value ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)).
4. **A field of an unticked group keeps its value** and is sent as edited, as any field a rule locks
   today (176); its keys stay in the file, inert, and come back into force when the box is ticked
   again. A check or refusal on such a field focuses its group's In use box (the control the rule
   follows).
5. **Changed mark.** Each box is its own field: it carries `.changed` and `Changed, not saved.` while
   its state differs from the read; the card's changed count counts each changed box once. Ticking it
   back clears its mark. (The five boxes write one key: the coder gives each its own field id, e.g.
   `spec-type:ngram-mod`.)
6. **What the save sends.** `spec-type` is sent when any In use box differs from the read or Fb sends
   it (40 F.11), as one value composed so:
   - the draft part: Fb's edited value's entries that are not `ngram-*` when Fb changes it, else the
     held value's entries that are not `ngram-*`, in their order;
   - then the held `ngram-*` entries (known or unknown) whose box is still ticked, in the held order;
   - then the newly ticked types, in the card's order (`ngram-mod`, `ngram-simple`, `ngram-map-k`,
     `ngram-map-k4v`, `ngram-cache`), whatever order they were clicked in;
   - entries joined by `,`; `none` and empty entries dropped; nothing left: `spec-type: null`.
   Ticking a box and unticking it again sends nothing. Fb's own `spec-type` uses this same
   composition, so one save never carries two views of the key.
7. **Assets.** The N-gram drafters row shows the composed `ngram-*` entries as edited, joined by `, `
   (`(none)` when none), as the Drafter row already follows Fb. The intro changes to
   `model-profile-assets-read-only` (new text below).
8. **An unknown n-gram entry** (an entry starting `ngram-` that is not one of the five, case kept:
   `ngram-Mod`, `ngram-foo`, hand-written) gets its own subgroup after `ngram-cache`, its `h4` the
   entry as written, holding only its In use box, checked, with the hint `model-profile-ngram-unknown-hint`
   (llama.cpp does not know it, the model cannot load, untick and save to remove it). Unticking it and
   saving drops it (B.1.6); kept ticked, the manager refuses the save (422 `not-one-of`), shown as
   B.1.9 says. The page never drops it by itself: the user sees it and decides. Unknown entries that do
   not start with `ngram-` are not this control's (out of scope).
9. **A 422 with field `spec-type`** (the manager's `not-one-of`, or any other): its text (the page's
   refusal table, `api-not-one-of`) under the first ticked unknown entry's box if there is one, else
   under the first ticked In use box, else under `ngram-mod`'s; `aria-invalid` on that checkbox,
   focus on it; the bar `save-refused`.
10. **The 409 clash** (DESIGN.md 5.2 "Clash line"). After the read again, each box the user did not
    change follows the fresh file; each box the user changed keeps the user's state, and shows the
    clash line only when the fresh file's membership of its type differs from the base's:
    `field-changed-elsewhere` with `{0}` = `spec-type = <fresh value>`, or
    `field-changed-elsewhere-unset` when the fresh section has no `spec-type`; then Use this value,
    named `Use this value for <type>` (the group's name, since every box's legend is `In use`). It
    sets the box to the fresh membership, removes the line and focuses the box. The bar's alert names
    the type. **Amends brief 40 1.10**: the draft picker's clash reads only `spec-type`'s entries that
    are not `ngram-*`, so a change of n-gram entries elsewhere never clashes with a draft edit.
11. **The bff skips the repo draft check when only n-gram entries change** (`model_profiles.rs` 1403
    to 1406): `draft_touched` counts `spec-type` only when its non-`ngram-*` entries differ between the
    file and the body. So an n-gram edit costs no Hugging Face round trip and cannot be refused by an
    unreachable Hugging Face. The coder of `pai-bff` changes the rule; no new key.
12. **The instance profile's model entry page** shows no In use box (`spec-type` is a model profile
    key, not a placement key: the card set drops the n-gram groups there, as today).

### B.2 States

| State | What shows |
|---|---|
| read, type listed | its box ticked, its group's fields enabled |
| read, type not listed | its box unticked, its fields disabled (drawn as disabled controls), no note |
| ticked or unticked, not saved | the box's changed bar and `Changed, not saved.`; the group follows at once; the Assets N-gram drafters row follows |
| unknown entry held | its own group, box ticked, the unknown hint |
| Save, 2xx | the marks clear; the read's `spec-type` is the composed value |
| Save, 422 field `spec-type` | B.1.9 |
| Save, 422 on a field of an unticked group | its text under that field, focus on its group's In use box |
| Save, 409 | B.1.10 |
| card loading | as the card today (skeleton); no box before the read |

### B.3 Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-profile-ngram-in-use` (new) | `In use` |
| `model-profile-ngram-use-toggle` (new) | `draft with {0}` ({0} the type, a literal) |
| `model-profile-ngram-use-hint` (new) | `Drafts tokens from the text already in the context, with no draft model; it can run beside a Draft model. Unticked, the settings below stay in the file and do nothing.\nDefault: off.\nFlag: --spec-type {0}` |
| `model-profile-ngram-cache-hint` (new) | `Drafts tokens from the text already in the context through llama.cpp's n-gram cache. It has no settings, and this page sets no cache files, so it learns from the context only.\nDefault: off.\nFlag: --spec-type ngram-cache` |
| `model-profile-ngram-unknown-hint` (new) | `llama.cpp knows no speculative type of this name, so the model cannot load while spec-type lists it. Untick it and save to remove it.` |
| `model-profile-assets-read-only` (changed) | `The Project URL cannot be changed here yet; it stays as the file has it. The Drafter follows the draft model picked above, and the N-gram drafters follow the In use boxes under Speculative decoding.` |
| `model-profile-ngram-off` | removed |

Reused: `field-changed-elsewhere`, `field-changed-elsewhere-unset`, `field-use-elsewhere`,
`field-use-elsewhere-for`, `api-not-one-of`, `save-refused`, `model-profile-value-none`,
`model-profile-ngram-drafters`. The group titles stay literals (the type names).

### B.4 Acceptance criteria (NG)

1. **42 NG.1 The boxes.** The Speculative decoding card's groups are, in order, Draft model,
   `ngram-mod`, `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`, `ngram-cache`; each n-gram group's
   first field is a group named `In use` holding one checkbox named `draft with <type>`, described by
   its hint; `ngram-cache` has no other field. With `spec-type = ngram-mod,draft-mtp` only
   `draft with ngram-mod` is checked.
2. **42 NG.2 Live enable.** Ticking `draft with ngram-simple` enables its two fields at once and
   unticking disables them, with no request sent; the focus stays on the box; no field's value
   changes; no `model-profile-ngram-off` text is anywhere on the page; the Draft model group's note is
   unchanged.
3. **42 NG.3 Changed mark.** A box differing from the read has the changed bar and
   `Changed, not saved.` in its description, the card's toggle says `1 changed` when the card is
   closed; ticking it back removes both.
4. **42 NG.4 The save's value** (B.1.6), each case sending exactly that `spec-type`:
   `draft-mtp` + tick `ngram-mod` gives `draft-mtp,ngram-mod`; `ngram-mod,draft-mtp` + untick
   `ngram-mod` gives `draft-mtp`; `ngram-mod` + untick gives `null`; absent + tick `ngram-cache` then
   `ngram-simple` gives `ngram-simple,ngram-cache`; `ngram-map-k,ngram-mod` + tick `ngram-simple`
   gives `ngram-map-k,ngram-mod,ngram-simple`; `none` + tick `ngram-mod` gives `ngram-mod`; tick then
   untick sends no `spec-type`.
5. **42 NG.5 With the draft picker.** Held `draft-mtp,ngram-mod`, the draft picked From the model's
   repo as a DFlash drafter and `ngram-simple` ticked: one save sends
   `spec-type = draft-dflash,ngram-mod,ngram-simple`; held `draft-mtp,ngram-mod` with a same-repo file,
   the draft moved to None and `ngram-mod` unticked: `spec-type: null`.
6. **42 NG.6 Fields of an unticked group.** Unticking `ngram-mod` after editing its Match length sends
   the edited `spec-ngram-mod-n-match` and the new `spec-type`; a check failure on that field (a value
   out of range) focuses `draft with ngram-mod`.
7. **42 NG.7 Assets.** The N-gram drafters row shows the edited entries (`ngram-mod, ngram-simple`
   after ticking `ngram-simple` on `ngram-mod,draft-mtp`; `(none)` after unticking all); the intro
   reads the new `model-profile-assets-read-only`.
8. **42 NG.8 Unknown entry.** `spec-type = ngram-mod,ngram-foo`: a group `ngram-foo` after
   `ngram-cache`, its box `draft with ngram-foo` checked and described by
   `model-profile-ngram-unknown-hint`. Unticking it and saving sends `spec-type = ngram-mod`; a save
   with it ticked and the stub's 422 `not-one-of` field `spec-type` shows `api-not-one-of` under that
   box, `aria-invalid` on it, focus on it, the bar `save-refused`.
9. **42 NG.9 Clash and Use this value** (B.1.10), the four cases (a) to (d) listed under this
   list, each after a 409 and the read again: which boxes follow the file, which keep the user's
   state, where the one clash line and its `Use this value for <type>` sit, what the button does, and
   that a fresh file changing only n-gram entries puts no line on the Draft model picker.
10. **42 NG.10 bff: no draft check for n-gram edits** (`cargo test -p pai-bff`). A profile with a
    same-repo `hf-repo-draft` and `model-draft` and `spec-type = draft-mtp`; a PUT with
    `spec-type = draft-mtp,ngram-mod` is written with no Hugging Face request (the test's HF stub
    records none); a PUT with `spec-type = draft-dflash` still runs the check (422
    `model-profile-draft-spec-type` against a listing that names the file an MTP drafter).
11. **42 NG.11 Strings and the entry page.** Every key of B.3 is in `en_US.json` with that text;
    `model-profile-ngram-off` is gone; the instance profile model entry page shows no `In use` group.
12. **42 NG.12 Layout** (UX check, the model profile page with the Speculative card open). Each In use
    box's legend sits in the label column on the checkbox's line (the field pattern of a checkbox with
    its own text, centres within 1 px at 1280); the box is the group's first field, `--space-5` under
    the `h4` as any field; no sideways scroll at 320 px; a disabled field under an unticked box is
    drawn as DESIGN.md's disabled controls; axe clean, light and dark, forced colours showing the box.

The cases of 42 NG.9:
(a) base `ngram-mod`, user ticks `ngram-simple`, fresh `ngram-mod,ngram-simple,ngram-map-k`: no line
anywhere, `ngram-map-k` ticked and unmarked, `ngram-simple` ticked and unmarked (now equal to the
file); (b) base `ngram-mod`, user unticks `ngram-mod`, fresh `ngram-mod,ngram-map-k`: no line,
`ngram-mod` unticked and marked, `ngram-map-k` ticked; (c) base `ngram-mod,ngram-simple`, user unticks
`ngram-simple`, fresh section with no `spec-type`: on `ngram-simple` the line
`Changed elsewhere: removed, so the default applies.` and `Use this value for ngram-simple`;
`ngram-mod` (unchanged by the user) follows the file, unticked; the bar's alert names `ngram-simple`;
pressing the button leaves `ngram-simple` unticked and unmarked, removes the line, focuses the box;
(d) base `draft-mtp`, user picks another draft row, fresh `draft-mtp,ngram-mod`: no line on the Draft
model picker, `ngram-mod` ticked.

### B.5 Accessibility (NG)

- Each box is a native checkbox inside a `fieldset` legend `In use`, inside the group the `h4` names,
  so it is heard as "ngram-mod group, In use group, draft with ngram-mod, checkbox, not checked", its
  hint as description ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the visible words are the name
  ([2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
- Ticking enables fields and moves nothing: no change of context
  ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)); the state is in the checkbox, not in colour
  ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color)).
- Use this value names its group, since five legends read `In use`
  ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels), [2.5.3](https://www.w3.org/TR/WCAG22/#label-in-name)).
- A refusal under the box with `aria-invalid` and the focus on it
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)); the unknown entry's hint says what
  to do ([3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)).
- Focus order: the Draft model group's fields, then per n-gram group its box then its fields
  ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). Box label at least 24 px high
  ([2.5.8](https://www.w3.org/TR/WCAG22/#target-size-minimum)); 320 px with no sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

### B.6 Out of scope (NG)

The lookup cache files of `ngram-cache` (user, 2026-10-14); a `pai` command for `spec-type`; unknown
entries not starting with `ngram-` (they stay in the draft part untouched); pruning a group's inert
keys when its box is unticked (nothing prunes today; a later slice if wanted); `none` beside other
entries: llama.cpp reads any `none` as no speculation at all (`common_speculative_types_from_names`),
while the page has always ignored it; NG's save drops it, a page that only reads it is unchanged.

### B.7 Tests that change (NG)

`fe/src/ModelProfileCards5.test.tsx` (the four groups and `model-profile-ngram-off`; a fifth group),
`fe/src/ModelProfileSave15.test.tsx` and `fe/src/test/bff.ts` (the `model-profile-ngram-off` copy);
`fe/src/ModelSource22E.test.tsx` 170, `fe/src/HearthAssets.test.tsx` 315,
`fe/src/ModelProfileCards1.test.tsx` 784, `fe/src/ModelProfileSave16.test.tsx`,
`fe/src/SameRepo40b.test.tsx`, `fe/src/FilePickers38F.test.tsx`: the changed
`model-profile-assets-read-only`; `fe/src/Rebase41.test.tsx` (the draft picker's clash now ignores
n-gram entries); `fe/ux/check.js` (a state with the Speculative card open; the stub's
`spec-type = ngram-mod,draft-mtp` at `fe/ux/stub.py` 568 already gives one ticked box);
`crates/bff/src/model_profiles.rs` tests for NG.10.
