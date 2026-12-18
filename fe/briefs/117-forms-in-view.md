# Brief 117: every form opened in place scrolls into view (PLAN.md step 37)

The user ruled on 2026-12-18 that every form opening in place at the end of a long page scrolls into view when it
opens, as brief 115 (CT115.6) does for the configuration's "Add a model profile" form. Criteria are `FV117.N` (no test
in `fe/src` or `fe/ux` uses that prefix). **No new strings.**

## What exists (measured)

I measured with `build/ux-review/117-now.js`: Chromium, window 1280 x 900 and 320 x 900, `fe/dist` built from the tree
at 649d111a. Each form was opened by a click on its button; Playwright first scrolls the button into view, as a user
would. "Bottom" is the form's bottom edge against the window's 900 px.

| Form (component) | Opened by | Focus at open (pinned by) | 1280: bottom | 320: bottom |
|---|---|---|---|---|
| New instance (`Instances.tsx`, Overview) | the `+` after the tiles | its ID field (17c.1) | 876 | **903** |
| New server profile (`ServerProfiles.tsx`) | the `+` after the table | Name (17b.1) | **911** | 864 |
| New instance profile (`InstanceProfiles.tsx`) | the `+` after the table | Name (26.4) | 882 | 864 |
| New model profile (`NewModelProfile.tsx`) | `#model-profiles-new` | Name (22 C.1) | **1109** (form 417 px tall) | 864 |
| New API key (`GatewayKeys.tsx`, last card of Gateway) | `#gateway-keys-new`, or the warning's "Create a key" (68 NK.5) | Name (GK.7) | 864 | 864 |
| Add another Shadow (`ShadowAnother.tsx`, a row under its row) | the row's copy button | its name field, text selected (88.13) | 676 | **1018** (form 445 px tall) |
| Add a model profile (`InstanceProfilePage.tsx`) | `#instance-profile-models-add` | **stays on the `+`** (83.1) | 900 (brief 115) | 900 (brief 115) |

- A bottom over 900 means the form's own buttons are below the fold. That happens in four of the cases.
- Where the bottom is 864, the form happens to be the last thing on a page that is already scrolled to its end.
- Focusing a field scrolls only that field into view, never the buttons under it.
- Brief 115's form ends exactly on the window's edge, which led to the `scroll-margin-bottom` advice.

Other forms in `fe/src`, out of scope because they do not open at the end of a page:
- the file browser and Hugging Face search (`BrowseFiles.tsx`, `HfSearch.tsx`) are dialogs;
- the name pencil (`NameEdit.tsx`) sits in the heading;
- sign-in (`SignIn.tsx`) is a page of its own;
- a tag's pill (`TagsField.tsx`) opens inside its row.

## The focus conflict, ruled

`fe/DESIGN.md` 5.2 "Create form in place" says "Opening moves the focus to the first field". Six forms do that. "Add a
model profile" does not: its focus stays on the `+` (brief 83's 83.1, pinned by `InstanceProfiles82.test.tsx`
"opening moves no focus beyond the + press").

**Ruling: keep both, and write the exception into the rule.** This slice moves no focus.

The exception has a reason. That form's first control is a select whose choice opens other content: a prepare card
(brief 99), Start from (brief 81). The `+` there is an APG Disclosure button
(https://www.w3.org/WAI/ARIA/apg/patterns/disclosure/), and a disclosure leaves the focus on its button. Changing it
would break 83.1 and the tests built on it for no gain the user asked for.

The rule's wording becomes "the first field, or, for the instance profile's Add a model profile form, the `+` itself
(83.1)" (FV117.7).

## Criteria

**FV117.1 One helper.** A new module `fe/src/revealForm.ts` exports `revealForm(form: Element | null): void`. It
calls `form?.scrollIntoView?.({ block: 'nearest' })` and nothing else:
- no `behavior` option: the page sets no `scroll-behavior`, so the jump is instant;
- the `?.` on the method: jsdom has no `scrollIntoView`.

Brief 115's inline `document.querySelector(...)?.scrollIntoView?.(...)` in `openAdd` is replaced by a call to the
helper, with the same element.

**FV117.2 When.** Each of the seven forms calls `revealForm` on its own `form` element exactly once per opening, right
after the opening has moved the focus where its pattern puts it (the table above). In practice that is in the same
effect or handler, after the `focus()` call. Details:

- **New instance.** Its form reads the instance profile pool at the open (17c.1), and the form grows when the answer
  lands. So it calls the helper once the read settles (the pool, or the failure text), not at mount. Still once per
  opening.
- **New API key.** It calls the helper on both of its openings. On the warning's press, the existing
  `el.scrollIntoView()` of Name (68 NK.5) runs first, as today, and the helper after it. The helper then moves the
  page only if the form's bottom is still out of view.
- **Opening only.** No call at a close (Cancel, Escape, or the opener pressed again), at a refusal, at a re-render, or
  when the form grows later (the copy select of "Start from", an error line). Only the opening is a press that should
  show its result.

**FV117.3 Room under the form.** A shared class `form-in-place` goes on each of the seven `form` elements, with one
rule in `fe/src/index.css`:

```
.form-in-place {
  scroll-margin-bottom: var(--space-5);
}
```

With it, a form that fits the window stops 24 px above the window's bottom edge, not on it. `scroll-margin` is read by
`scrollIntoView` (CSS Scroll Snap Module Level 1, https://www.w3.org/TR/css-scroll-snap-1/#scroll-margin). It does
not change where the focus scrolls, because a focused field is a different target.

**FV117.4 What the user sees** (the outcome the probe checks), after a press on the opener at any width:

- **A form that fits.** If the form's height plus 24 px fits the window, the whole form is in view, its buttons row
  included, with at least 24 px under it, unless the page ends first (the page cannot scroll past its end).
- **A form taller than the window** (the New model profile form at 200 % text): its top meets the window's top, and
  the focused field (its first) is in view.
- **A form already in view** does not move.
- **Focus.** It is where the table says, unchanged.

WCAG and design references:
- [3.2.2 On Input](https://www.w3.org/TR/WCAG22/#on-input): a press shows its result.
- [2.4.11 Focus Not Obscured (Minimum)](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum): the focused field
  stays in view.
- `fe/DESIGN.md` principle "actions at the top and sticky": a form's own Create and Cancel are its actions, and they
  must be reachable without a hunt.

**FV117.5 `fe/src` tests.** jsdom has no layout. Use a spy on `Element.prototype.scrollIntoView`, installed and
removed per test (as `BindChoice66e.test.tsx` does). Each of the six forms not covered by 115 gets a test that:

- the opening calls it once, on that `form` (found by its accessible name: the form's heading), with
  `{ block: 'nearest' }`;
- the opener pressed again, or Cancel, adds no call;
- for New instance: the call comes after the pool answer, and there is none before it;
- for New API key: the warning's press gives the NK.5 call on Name first, then this one on the form;
- the form has the class `form-in-place`.

The existing focus tests (17b.1, 26.4, 22 C.1, 17c.1, GK.7, 88.13, 83.1) keep passing unchanged. A unit test of
`revealForm` covers `null` (no throw), an element without `scrollIntoView` (no throw), and the one call with
`{ block: 'nearest' }`. A CSS test reads the `.form-in-place` rule from `index.css`.

**FV117.6 UX check.**
- **New probe `form-in-view`**, with the form's selector as its argument. It checks the FV117.4 outcome, where
  `H` is `innerHeight`:
  - if `form.height + 24 <= H`: `top >= -1`, and `bottom <= H - 24 + 1`, or `bottom <= H + 1` when
    `scrollY + H >= scrollHeight - 1` (the page is at its end);
  - otherwise: `|top| <= 1`;
  - `document.activeElement` is the pattern's target;
  - no sideways scroll.
- **The probe goes on the existing states** `instances-new`, `server-profiles-new`, `instance-profiles-new`,
  `model-profiles-new`, `settings-gateway-key-new` and `shadow-another-form`, after their existing `opens`. Brief
  115's `add-form-in-view` on `instance-profile-add-long` becomes this probe too.
- **One new state, `shadow-another-long`**: `set: 'session=admin&placement=long'`,
  `hash: '#/profiles/instance/coder'`, `opens: [{ click: '#model-Qwen3-27B-another', then: 'main tr.confirm-row form' }]`,
  probe `form-in-view`. Measured: at 320 px this form ends at 1018 today, so the state fails before the change.
- The states run at both widths, both themes and both text modes, as the check's matrix does.

**FV117.7 `fe/DESIGN.md`** (I write these at review, when the brief is met):
- **"Create form in place":** "Opening moves the focus to the first field" gains the 83.1 exception. The brief 115
  sentence loses "for now". It becomes: every form that opens in place calls `revealForm` once at its opening, after
  its focus move (New instance: after the pool answer), and carries `.form-in-place` (`scroll-margin-bottom:
  var(--space-5)`) (briefs 115, 117).

## Out of scope

- Moving any focus: see the ruling above.
- Revealing a form again when it grows after the opening (a refusal's alert, the copy select). The focus rules of
  those changes already bring their control into view.
- The dialogs, the name pencil, the tag pill and sign-in (listed above).
- Confirm in place (a delete's question): it is a short row, not a form at the end of a page.

## Files

- New `fe/src/revealForm.ts` (FV117.1).
- `fe/src/index.css`: FV117.3.
- `fe/src/Instances.tsx`, `ServerProfiles.tsx`, `InstanceProfiles.tsx`, `NewModelProfile.tsx`, `GatewayKeys.tsx`,
  `ShadowAnother.tsx`, `InstanceProfilePage.tsx`: the call and the class.
- Tests:
  - a new `fe/src/FormsInView117.test.tsx`, with the 115 test kept;
  - `fe/ux/check.js`: the probe `form-in-view`, the six existing states, and `shadow-another-long`.
- No stub change.
