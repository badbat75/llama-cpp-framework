# Brief 113: the brief 112 review's advice (PLAN step 40)

The four pieces of advice from the brief 112 review, ruled in by the coordinator (2026-12-18). Criteria are
`RA113.N`; test names cite `113 RA113.N`. Each part is independent. Screenshots that showed each defect are in
`build/ux-review/112/` (`long-320-dark.png`, `c-outside-1280-light.png`, `c-add-unnamed-1280-light.png`).

## Part 1. The delete confirm's in-use line lists the profiles (RA113.1 to RA113.3)

What exists. `fe/src/DeleteFiles.tsx` `FileRow` (233 to 263): a file another profile links is a disabled box
whose `label.check` holds, after the file's words, the reason `delete-file-in-use` "In use by {0}: kept." with
`{0}` = `file.usedBy.join(', ')`. `usedBy` is an array in `GET /api/profiles/model/{id}/files`
(`fe/briefs/api-contract.md`), but the join makes "qwen4-35b-vision, embed-test" ambiguous: a profile name may
hold `", "` (brief 112 Part F). `fe/src/PrepareDone.tsx` 326 to 336 (the copy's kept line) joins the same way.
A `ul` cannot go inside the `label`: a label holds phrasing content only
([HTML, the label element](https://html.spec.whatwg.org/multipage/forms.html#the-label-element)).

**RA113.1** With **one** profile in `usedBy`, nothing changes (today's line, inside the label, part of the
box's name). With **two or more**:
- the reason span inside the label reads `delete-file-in-use-many` ("In use by the model profiles below:
  kept."), still in the label, so the box's accessible name still carries why it is off (48.25);
- right after the `label`, as its next sibling, a `ul` with one `li` per `usedBy` entry, in the array's order,
  each name whole (a name with `", "` one item), with an id; the checkbox's `aria-describedby` names that id, so
  a screen reader hears the names after the box's name ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships),
  [4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value));
- the list's left edge is the reason text's left edge (the label's second grid column) within 1 px, its top
  `--space-1` under the label's bottom within 1 px, its text `--muted` as the reason is, no sideways scroll at
  320 px ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow)). A long unbroken name wraps inside its item (a block
  `li` breaks with the inherited `break-word`, measured in the 112 review).

**RA113.2** The copy's kept line (`PrepareDone.tsx` `offerOf`) follows the same rule: one profile, today's
`prepare-copy-kept` sentence; two or more, a `p` with `prepare-copy-kept-many` ("The llama.cpp copy stays: the
model profiles below use it.") and right after it a `ul` of the names, one per item.

**RA113.3** Pins that flip, rewritten, not deleted:
- `fe/src/DeleteFiles48c.test.tsx` 48.25 (~331 to 345, both surfaces) and the list's 48.25 (~790 to 800): the
  fixture `VISION_IN_USE` has two users, so the reason is `delete-file-in-use-many`, still in the label and in
  the box's name; the two names are two `li` of the list after the label, in the box's description. 48.26
  (~375 to 388, one user `embed-test`) stays as it is.
- `fe/src/PrepareCopy99b.test.tsx` 405 and 630 (one user) stay; add one case with two users (one holding
  `", "`).
- UX check: the stub's `LINKED_FILES` (`fe/ux/stub.py` 114) gives the vision row `["qwen4-35b-vision",
  "embed, test"]` (a comma inside a name); the state `model-profile-delete-files` (and every state opening the
  confirm with `linked=mixed`) gains, in its probe or `expect`, two `li` under the vision box and no sideways
  scroll. The stub's `copy=kept` (line 69) gains a value `copy=keptmany` with two users, used by a new state
  `prepare-copy-kept-many` built like the existing `prepare-copy-kept` state (`fe/ux/check.js` ~2942).

## Part 2. The outside-catalog card offers Cancel only (RA113.4, RA113.5)

What exists (`fe/src/StrataPrepare.tsx`, brief 112 SA112.7, SA112.8): for a build outside the catalog the
actions row still draws Prepare, `aria-disabled`, styled like Cancel, described by the notice. It reads as a
live button where nothing can start.

**RA113.4** For that build (`custom && !canStart && missing.length === 0`) the `.save-actions` row holds
**Cancel alone**: no Prepare button is drawn. The notice keeps its text and place but is no element's
description (no `aria-describedby` points to it; its `id` may go). With several builds, picking a build that
can start draws Prepare again, enabled, and picking the outside one takes it away; the focus stays on the
radio picked ([3.2.2](https://www.w3.org/TR/WCAG22/#on-input): a change of the choice shows or hides a button
after the focus, not before it). Other blocked builds (missing files, non-custom cannot start) keep their
disabled Prepare as today.

**RA113.5** Pins that flip (`fe/src/StrataOutsideCatalog112.test.tsx`): "the notice ... is the description of
Prepare" (81 to 98) becomes "no button is described by the notice, and the row holds only Cancel"; "Prepare
sends nothing" (114 to 127) becomes "no Prepare button; Cancel is enabled and closes the card"; the several
builds case (129) adds "Prepare absent with the outside build picked, present with the other". UX state
`prepare-add-custom` stays; `prepare-card-geometry` needs no change (it reads no Prepare).

## Part 3. A no-Add branch's own button joins the action row (RA113.6, RA113.7)

What exists (`fe/src/InstanceProfilePage.tsx` ~2163 to 2410, brief 112 SA112.1): in the names-failed branch
the form shows its line, then "Read again" (`NamesFailed`, left-aligned) on its own line, then the
`.save-actions` row with Cancel (right-aligned): two buttons on two lines at opposite ends. The read-failed
branch with an ended session shows "Sign in" the same way.

**RA113.6** In the add form's branches without Add, the branch's own button goes **into** the `.save-actions`
row, **before** Cancel: names-failed: `[Read again] [Cancel]`; read failed with an ended session: `[Sign in]
[Cancel]`; read failed without it and loading: `[Cancel]`; add-none: `[Cancel]` (its Model profiles link stays
a link in its paragraph: a link is not an action of the form). Each button keeps its class (`secondary`), id,
handler and focus behaviour (Read again keeps the focus while it reads and moves it to the heading once read,
28 V2b.1; Sign in returns the focus to its id after the dialog). The row stays the form's last element child.
The Tab order is unchanged (Read again or Sign in, then Cancel). The row's buttons are `--space-2` apart, the row's own gap (`.save-actions`, `index.css`
4146), as in the select branch's row. The select branch is unchanged.

**RA113.7** Pins that flip: `fe/src/InstanceAddCancel112.test.tsx` SA112.1 (180 to 199) for the names-failed
and the signed-out read-failed branches: the row's buttons are `[Read again, Cancel]` and `[Sign in, Cancel]`;
`fe/src/InstanceProfiles82.test.tsx` names-failed shape (~275 to 290): "Read again is the last button before the
row" becomes "Read again is the first button inside the row, Cancel the second". `fe/ux/check.js`
`addFormCancel`: "exactly one Cancel" becomes "Cancel is the row's last button, and the row holds no other
button than the branch's own" (one button in `instance-profile-add-none`, two in `instance-profile-add-unnamed`,
whose `then` may keep waiting on Cancel).

## Part 4. The shared-file alert's words around its list (RA113.8, RA113.9)

What exists (brief 112 SA112.14): the alert is a `p` with `api-model-profile-file-shared-by` ("{0} is also
used by the model profiles below, so nothing was removed. Its box is now unavailable: delete again without
it.") then the list. The sentence ends before the list it introduces, and on the copy delete
(`PrepareDone.tsx`) there is no box to speak of.

**RA113.8** With at least one profile, the alert `div[role="alert"]` holds, in this order: a `p` with
`api-model-profile-file-shared-by` (new text below), the `ul` of profiles (unchanged), and, **only where the
confirm has a file list with boxes** (the list's `RowConfirm`, the model page's `ConfirmDelete`), a second `p`
with `api-model-profile-file-shared-next`. The copy delete (`PrepareDone.tsx`) draws the first `p` and the list
only. The fallback with no profiles (`api-model-profile-file-shared`, an older manager) is unchanged.

**RA113.9** Pins that flip: `fe/src/StrataFollowUps105.test.tsx` 105.12 and `fe/src/DeleteFiles48c.test.tsx`
SA112.14/15 (the alert's children: `p`, `ul`, `p` on both confirm surfaces);
`fe/src/PrepareCopy99b.test.tsx` SA112.15 (`p`, `ul`, no second `p`). `fe/src/test/bff.ts` gets both texts. The
UX state `model-profile-shared-alert-105` keeps its wait on `li:text-is("c-three, d")` and its `shared-alert-items`
probe.

## Strings (`fe/src/strings/en_US.json`)

Changed:

    "api-model-profile-file-shared-by": "Nothing was removed. {0} is also used by these model profiles:"

New:

    "api-model-profile-file-shared-next": "Its box is now unavailable: delete again without it.",
    "delete-file-in-use-many": "In use by the model profiles below: kept.",
    "prepare-copy-kept-many": "The llama.cpp copy stays: the model profiles below use it."

Unchanged: `delete-file-in-use`, `prepare-copy-kept`, `api-model-profile-file-shared`, `confirm-cancel`,
`read-again`, `session-sign-in`. No em-dash.

## Files the coder touches

`fe/src/DeleteFiles.tsx`, `fe/src/PrepareDone.tsx` (1, 4), `fe/src/StrataPrepare.tsx` (2),
`fe/src/InstanceProfilePage.tsx` (3), `fe/src/RowDelete.tsx`, `fe/src/ModelProfilePage.tsx` (4),
`fe/src/index.css` (1: the list after a `label.check` in `fieldset.delete-files`), `fe/src/strings/en_US.json`.
The tester: the tests named above, `fe/src/test/bff.ts`, `fe/ux/stub.py` (`LINKED_FILES`, `copy=keptmany`),
`fe/ux/check.js` (`addFormCancel`, the delete-files probe, `prepare-copy-kept-many`).

## Out of scope

The manager's dedup of same-name holders and "only the first shared file is named" (step 26, noted); the
non-custom cannot-start card; the select branch of the add form.

Not measured in a browser: a deploy was rewriting `fe/dist` while this brief was written. The geometry in
RA113.1 and RA113.6 is for the UX check to pin and for the review to measure.
