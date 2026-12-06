# Brief 43: the Speculative decoding card's follow-ups (after brief 42)

Criteria are numbered **43.n**; test names cite them so (`43.4`). One slice, 12 criteria. Builds on
brief 42 NG (9b568f1b). `PLAN.md` step 19, 19c, "DR and NG built 2026-12-06 ... left from the
designer's review", and the user's requirement of 2026-12-06: an unticked n-gram group hides its fields.

## 0. What exists (main at f36336a4)

- `fe/src/ModelProfileCards.tsx` 1103 to 1312: the card `speculative-decoding` has no `introLines` and no
  `about`; its groups are Draft model (`model-profile-draft-model-group`, "Draft model (draft-mtp,
  draft-dflash, draft-dspark, draft-simple)", three lines at 320 px), `ngram-mod`, `ngram-simple`,
  `ngram-map-k`, `ngram-map-k4v` (each `enabledBy` its type, first row `ngramUse(type,
  model-profile-ngram-use-hint)`), `ngram-cache` (its box only), then one group per unknown `ngram-*`
  entry (`unknownNgramGroups`, 300, its box's hint `model-profile-ngram-unknown-hint`).
- Every In use box is a `CheckboxField` with `hinted` (`NgramField`, 2856): an About after the `In use`
  legend. The four known boxes' About texts are the same words but for the flag.
- An unticked group's fields are drawn disabled (`ruleLocked` on `specGroupOn`, 2071); at 320 px the
  open card is about 2000 px tall (designer's review of brief 42, `build/ux-review/b42/`).
- A refusal on a field of an unticked group focuses the group's box (`ModelProfilePage.tsx` 2148,
  `ngramBoxKeyOf`); `reveal(key)` opens the card first.

## 1. The design

1. **One card intro instead of four Abouts.** The card gets `introLines` from
   `model-profile-speculative-intro` (drawn by `CardIntro` as the card's first paragraph, `p.intro`, no
   card About). The four known boxes lose their About (`hinted` off, no hint): what was said four times
   is said once, above every group, and the box's own text `draft with <type>` already names the value
   `spec-type` gets. `model-profile-ngram-use-hint` is removed. `ngram-cache` keeps its About (its hint
   is its own words). Why (preference): four identical About buttons are four Tab stops that teach
   nothing new after the first.
2. **Draft model heading.** `model-profile-draft-model-group` becomes `Draft model`; the four drafter
   types move into the intro's first sentence. The heading no longer wraps at 320 px.
3. **The unknown entry's note.** An unknown entry's group shows `model-profile-ngram-unknown-hint` as a
   visible `p.note` right after its `h4`, inside the `role="group"` division, before the box (the place
   and look of today's `model-profile-draft-group-off` note), with id
   `model-profile-group-<entry>-note`. The box's `aria-describedby` names that id (first, before
   `Changed, not saved.` and an error). The unknown box has **no About**: its only text is now on screen
   (this differs from the coordinator's scope line, which kept it; a second copy behind a button adds a
   Tab stop and nothing else).
4. **An unticked n-gram group hides its fields** (user, 2026-12-06; the exception is in
   `fe/DESIGN.md` 5.2 Field, "Disabled controls stay readable"). In each of the four known groups the
   rows after the box sit in one wrapper `div` with id `model-profile-group-<type>-fields` and the
   native `hidden` attribute while the group is hidden (kept in the DOM so `aria-controls` always points
   at an element; the wrapper carries no class that sets `display`). The group is **shown** while its
   box is ticked as edited, or while any field of the group carries an error (1.7); else hidden. The
   box gets `aria-expanded` (`true` shown, `false` hidden) and `aria-controls` the wrapper's id.
   `ngram-cache` and unknown boxes have no wrapper, no `aria-expanded`, no `aria-controls`. The Draft
   model group is unchanged (its off note and disabled fields): its switch is the picker in Assets, so
   hiding its fields would hide what to do.
5. **Values are kept and sent exactly as today** (42 NG.4, NG.6). Hiding changes no draft value, no
   default box state and no key of the save: a field edited, then hidden by unticking, is still sent as
   edited. Ticking again shows each field as it was left (value and default box). Ticking or unticking
   moves no focus (the focus stays on the box) and sends no request.
6. **Changed count.** Unchanged rule: the card's count counts each changed field, hidden ones included,
   since Save sends them; the intro's last clause tells why a hidden field still counts.
7. **A check failure or a 422 on a field of an unticked group** (the page's own range check, or a 422
   whose `field` is one of the group's keys): the group is shown (1.4); the error text is under the
   field and `aria-invalid` on its control, as today; the control is disabled by the group rule, so the
   focus goes to the group's box, as `fe/DESIGN.md` 5.2 Error says for a disabled control and 42 NG.6
   does; the box's `aria-describedby` also names that field's `-error` id, so the box speaks the
   error where the focus lands ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)). The group
   hides again when its errors clear (the next save clears them, `fields.set({})`) while the box is
   still unticked. The bar shows `save-refused` (422) or the check line, as today.
8. **After a 409** (42 NG.9): each box takes its rebased state and its wrapper follows it.
9. **Unchanged:** the instance profile model entry page (no n-gram groups), Assets, the save's
   composition, the Draft model group.

## 2. States

| State | What shows |
|---|---|
| read, type listed | box ticked, `aria-expanded="true"`, fields shown |
| read, type not listed | box unticked, `aria-expanded="false"`, only the `h4` and the box |
| ticked or unticked, not saved | wrapper follows at once; box changed bar; count as 1.6 |
| unknown entry held | `h4`, the note, the box (ticked, no About) |
| check or 422 on a hidden field | group shown, error under the field, focus on the box (1.7) |
| 409 rebase | boxes per 42 NG.9, wrappers follow |
| loading | as today (no box before the read) |

## 3. Texts (`fe/src/strings/en_US.json`)

| Key | English |
|---|---|
| `model-profile-speculative-intro` (new) | `Draft model applies to the draft model or drafter picked in Assets (draft-mtp, draft-dflash, draft-dspark, draft-simple). An n-gram drafter drafts from the text already in the context, needs no draft model and can run beside one: tick In use to run it and show its settings; unticked, they are hidden, stay in the file and are saved as they are.` |
| `model-profile-draft-model-group` (changed) | `Draft model` |
| `model-profile-ngram-use-hint` | removed |

Unchanged and reused: `model-profile-ngram-unknown-hint` (now a visible note),
`model-profile-ngram-cache-hint`, `model-profile-ngram-in-use`, `model-profile-ngram-use-toggle`.

## 4. Acceptance criteria

1. **43.1 Intro and heading.** With the Speculative decoding card open, its body's first paragraph is
   `p.intro` with the text of `model-profile-speculative-intro`; the card heading has no About
   toggle; the first group's `h4` reads exactly `Draft model`.
2. **43.2 No About on the known boxes.** The boxes `draft with ngram-mod`, `-simple`, `-map-k`,
   `-map-k4v` have no About button in their field and no hint id in their `aria-describedby`;
   `draft with ngram-cache` keeps its About with `model-profile-ngram-cache-hint`.
3. **43.3 Unknown note.** `spec-type = ngram-mod,ngram-foo`: in group `ngram-foo`, a `p.note` with the
   text of `model-profile-ngram-unknown-hint` and id `model-profile-group-ngram-foo-note` comes after
   the `h4` and before the box; the box's `aria-describedby` starts with that id; the field has no
   About button.
4. **43.4 Hidden while unticked.** `spec-type = ngram-mod,draft-mtp`: `ngram-mod`'s box has
   `aria-expanded="true"` and `aria-controls="model-profile-group-ngram-mod-fields"`, that wrapper has
   no `hidden` and its three fields are in it; each of `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`
   has `aria-expanded="false"`, its wrapper has `hidden` and holds all of the group's fields (no field
   of the group outside it, none reachable by Tab or by role queries); `ngram-cache` and an unknown
   box have neither attribute. The Draft model group still shows `model-profile-draft-group-off` and
   disabled fields when off.
5. **43.5 Live, focus kept.** Ticking `draft with ngram-simple` removes `hidden` from its wrapper and
   sets `aria-expanded="true"`, unticking puts both back; the focus stays on the box both times; no
   request is sent.
6. **43.6 Values kept.** Tick `ngram-simple`, clear its Lookup n-gram default box, type `20`, untick:
   Save sends `spec-ngram-simple-size-n = 20` and `spec-type` as 42 NG.4 composes it; tick again before
   saving instead: the field shows `20` with its default box clear.
7. **43.7 Count.** After 43.6's untick (box back to the read, field still changed), the closed card's
   toggle says `1 changed`.
8. **43.8 Error on a hidden field.** As 43.6 but typing `0` (out of range), untick, Save: the wrapper
   loses `hidden`, the box has `aria-expanded="true"` and stays unticked, the range text is under the
   field with `aria-invalid="true"` on its control, the focus is on `draft with ngram-simple`, whose
   `aria-describedby` names `model-profile-spec-ngram-simple-size-n-error`. The same with a 422
   `{field: "spec-ngram-simple-size-n"}` from the bff (stub), the bar showing `save-refused`.
9. **43.9 Rebase.** 42 NG.9 case (a): after the read again `ngram-map-k`'s wrapper has no `hidden`;
   case (b): `ngram-mod`'s wrapper has `hidden`.
10. **43.10 Strings.** The keys of section 3 have those texts; `model-profile-ngram-use-hint` is gone
    from `en_US.json` and from the code; no em-dash.
11. **43.11 UX check: DR.6** (`fe/ux/check.js`, section 5). The state `model-profile-repo-draft-tags`
    and its probe pass in Chromium, Firefox and WebKit at 1280 and 320 px, light and dark.
12. **43.12 UX check: NG.12 and this brief** (section 5). The four `model-profile-ngram-*` states and
    their probe pass in the three engines at both widths and themes, axe clean.

## 5. UX check states (the tester adds them to `fe/ux/check.js`; selectors from `build/ux-review/b42/r42.js`)

**Stub (`fe/ux/stub.py`), two new knobs, both reset by the state reset like the others:**

- `draftlist=shared`: `GET /api/hf/files` adds two model rows to `HF_FILES["files"]`: tag `q4_k_s`, file
  `alt/gemma-3-1b-it-` + 40 `x` + `-q4_k_s.gguf`, size 2 250 000 000, value `hf-repo`
  `<HF_REPO>:q4_k_s-alt`; tag `""`, file `plain/model-without-tag.gguf`, size 2 300 000 000, value
  `<HF_REPO>:plain` (both `default: False`, built with `hf_quant`'s shape).
- `spec=unknown`: the model profile document's `spec-type` is `ngram-mod,ngram-foo,draft-mtp`.
  `specput=1`: a model profile `PUT` answers 422 `{key: "not-one-of", args: ["spec-type",
  "ngram-mod,ngram-foo", "none, ..."], field: "spec-type"}`.

**States** (all `hash: #/profiles/model/${MODEL_PROFILE_ID}`, expect `#page-heading`):

| Name | set | opens (click, then wait) |
|---|---|---|
| `model-profile-repo-draft-tags` (probe `draft-rows`) | `session=admin&main=repo&draft=repo&draftlist=shared` | `#model-profile-assets-toggle`, then `main fieldset.hf-quants:has(legend .visually-hidden:text-is("Draft model")) input[type="radio"]` |
| `model-profile-ngram` (probe `ngram`) | `session=admin` | `#model-profile-card-speculative-decoding-body-toggle` (only if its `aria-expanded` is not `true`), then `#model-profile-spec-type\:ngram-mod-control` |
| `model-profile-ngram-ticked` (probe `ngram`) | `session=admin` | as above, then click `#model-profile-spec-type\:ngram-simple-control`, wait `#model-profile-group-ngram-simple-fields:not([hidden])` |
| `model-profile-ngram-unknown` (probe `ngram`) | `session=admin&spec=unknown&specput=1` | open the card, click `#model-profile-spec-type\:ngram-simple-control`, then `main .save-bar button.primary`, wait `#model-profile-spec-type\:ngram-foo-error` |
| `model-profile-ngram-hidden-error` (probe `ngram`) | `session=admin` | open the card, tick `ngram-simple`, click `#model-profile-spec-ngram-simple-size-n-box`, fill `#model-profile-spec-ngram-simple-size-n-control` with `0`, untick `ngram-simple`, click `main .save-bar button.primary`, wait `#model-profile-spec-ngram-simple-size-n-error` |

**Probe `draft-rows`** (42 DR.6), element boxes, in the Draft model Repo file list
(`fieldset.hf-quants` whose hidden legend is `Draft model`): every label's text rects start right of
its radio's right edge (wrapped lines and the main row's muted reason included); each text node holding
`llama.cpp` U+00A0 `default` has all its client rects on one top; no text in `main` contains
`llama.cpp's default` with a U+0020; the list holds a row `Model: q4_k_s (alt/...)` and one
`Model: plain/model-without-tag.gguf` (the shared and empty tag forms of 42 DR.2).

**Probe `ngram`** (42 NG.12 and 43.4), element boxes, in `#model-profile-card-speculative-decoding-body`:

- the body's first visible element is `p.intro`;
- at 1280 px each In use field's `.field-label` centre within 1 px of its checkbox's centre; in each known n-gram group
  (`ngram-mod`, `ngram-simple`, `ngram-map-k`, `ngram-map-k4v`, `ngram-cache`) the gap from the
  `h4`'s bottom to its first fieldset's top equals the Draft model group's gap from its `h4`'s bottom
  to its first fieldset's top, within 1 px (both read in the same state and width; no token value is
  assumed: every subgroup measured 4 px in the review of brief 43, not `--space-5`), except an unknown
  group, where the order is `h4`, `p.note`, box fieldset (tops increasing);
- every wrapper `[id$="-fields"]` with `hidden` has computed `display: none` and no box; every box
  with `aria-expanded="false"` controls a hidden wrapper, `"true"` a shown one;
- in `model-profile-ngram-hidden-error`: the wrapper of `ngram-simple` shown, the focused element is
  `#model-profile-spec-type:ngram-simple-control`, not under the sticky Save bar (2.4.11);
- the Draft model `h4` is one line (its height under 1.5 times its line height) at 320 px.

## 6. Accessibility

- The box is a native checkbox with `aria-expanded` and `aria-controls`; ARIA 1.2 lists `checkbox` among
  the roles that use `aria-expanded` ([WAI-ARIA 1.2, aria-expanded](https://www.w3.org/TR/wai-aria-1.2/#aria-expanded)),
  so a screen reader hears "draft with ngram-simple, checkbox, not checked, collapsed" and the change of
  state when ticked ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)). GOV.UK records that a
  conditional reveal that does not say it is shown fails 4.1.2
  ([GOV.UK Design System, Checkboxes](https://design-system.service.gov.uk/components/checkboxes/)):
  `aria-expanded` is what says it here.
- Hidden fields are out of the Tab order and the accessibility tree (`hidden`); ticking moves no focus
  and changes no value ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input)). Focus order per group: the
  box, then its fields when shown ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)).
- An error on a hidden field shows the field and is spoken at the box
  ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)); the focused box is not under the Save
  bar ([2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum)).
- The unknown entry's note is on screen and the box's description
  ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [3.3.3](https://www.w3.org/TR/WCAG22/#error-suggestion)). 320 px with no sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)).

## 7. Out of scope

Hiding the Draft model group's fields (1.4); a line telling how many hidden fields changed; pruning a
hidden group's keys; Assets; the instance profile entry page.

## 8. Tests that change

`fe/src/NgramDrafters42.test.tsx` (About on the boxes, `model-profile-ngram-use-hint`, disabled fields
under an unticked box: now hidden), `fe/src/ModelProfileCards5.test.tsx`,
`fe/src/ModelProfileSave15.test.tsx`, `fe/src/InstanceProfiles3.test.tsx` (the Draft model heading),
`fe/src/test/bff.ts` (strings copy), any test that queries a field of an unticked n-gram group by role
(now hidden): tick its box first.

## Follow-ups (not in this brief)

The designer's advice from the review of brief 43, for the coordinator to plan as a next slice; each
is a preference until measured.

1. **Fold In use into the heading.** Each n-gram group draws its `h4` and then an `In use` field whose
   box says `draft with <type>`: two lines naming one switch. Put the box on the heading's line (the
   checkbox before the group name, the `h4` text its label), dropping the `In use` legend row: one
   line less per group, five fewer rows on the card, and the switch reads as the group's own.
2. **Shorten the intro to at most 3 lines at 1280 px** (4 today). Proposed text for
   `model-profile-speculative-intro`: `Draft model uses the drafter picked in Assets (draft-mtp,
   draft-dflash, draft-dspark, draft-simple). An n-gram drafter drafts from the context and needs no
   draft model: tick In use to run it and show its settings; unticked, they stay hidden and are saved
   as they are.` Measure its line count at 1280 px before adopting it.
3. **Show why the focus is on the box after a refused save** (43.7, 43.8). The focus lands on an
   unticked checkbox while the error sits under a field below it; a sighted keyboard or mouse user sees
   no link between them, and a script `focus()` may draw no ring (`:focus-visible` is the browser's
   choice). Either a visible hint under the box naming the field in error, or the box forced to show
   the focus ring (a class set with the focus) until it loses the focus
   ([2.4.7](https://www.w3.org/TR/WCAG22/#focus-visible), [3.3.1](https://www.w3.org/TR/WCAG22/#error-identification)).
