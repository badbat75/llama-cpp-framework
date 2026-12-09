# Brief 50: the download and picker follow-ups (CM7f)

Criteria are numbered **50.n**, and test names cite them so (`50.4`). No `50.` id exists in `fe/src` (grep,
2026-12-09). This is one slice of the tester's size: 50.1 to 50.12.

Source: the designer's reviews of CM7a-d (brief 48) and of CM7e (brief 49). CM7e is committed
(3d478724), and CM8b (00a033c0) removed the download warning. The reviewer's code notes on both
slices are another slice, and are not here. Every figure below was measured on 2026-12-09 in
Chromium, Firefox and WebKit against `fe/ux/stub.py`. The scripts are in `build/ux-review/cm7e/`:
`m50.js`, `track.js`, `lines.js` and `browse.js`.

---

## 0. What exists, as measured

- **After a 202 the panel is empty.** 150 ms after the create's 202, the Download panel shows only its
  `h2` "Download". The state sentence, the bar, the figures and Cancel arrive with the first
  `GET /api/downloads`, 0.7 s later on a held read. That gap shows an empty box under the focused
  heading.
- **The sidecar lines span both columns.**
  - Where: `NewModelProfile.tsx` 671-682, `p.muted` children of the form placed after
    `ModelSourceFields`.
  - What: they start at x 288 at 1280 px, in the label column, while the repo field's input starts at
    x 552.
  - The drafter line names the file with its folder, for example
    `mtp/gemma-3-1b-it-MTP-Q8_0.gguf`.
- **Create and Cancel move while sending.** The form's status line (`p.save-status`, 721) comes before
  `div.save-actions` (744). It is 0 px tall while empty and 26 px tall once it reads
  `create-download-starting`. So both buttons drop 26 px at the moment they are pressed.
  `fe/DESIGN.md` "Create form in place" already orders them "Create (primary) and Cancel, a status
  line and the alert place".
- **The panel sits on the page and its track is faint.**
  - The panel: `section.download-panel` is transparent, so it sits on `--page` (#f7f1e8 light,
    #1b1714 dark). The table below it sits on its card, `--bg` (#fffdf9, #231d19).
  - The track: the native `<progress>` draws its track as a thin grey outline, hard to see in both
    themes.
- **After a refused save, the reason is out of view** (brief 49, 49.5). The focus goes to the Model
  file combobox with a plain `focus()`. Chromium scrolls the combobox to the viewport's top edge
  (y -0.3 at 1280 px), and WebKit leaves it at y -8.6 at 320 px. Either way the notice above it,
  which says why a file is needed, is scrolled away, and the top of the focus ring is cut.
- **The two held-key lines are long.** `mmproj-download-dropped` takes 6 lines at 1280 px and 9 at
  320 px. `draft-download-dropped` takes 5 lines at 1280 px and 7 at 320 px. Their column is 358 px
  at 1280 px.
- **The held-key notice touches the row above.** The notice of 49.4 and 49.9 starts 0 px under the
  Engine row (`dl.assets`) in all three engines.
- **The changed bar stops short of a filled status line.**
  - The bar: `.source-picker.changed::before` has `inset-block: var(--space-3)` (index.css
    1815-1820).
  - The problem: when the picker's status line holds text (after a pick from the folder), the bar
    ends 12 px above that line's bottom, at 1280 and 320 px in all three engines.
  - Not in the UX check: since CM7e, the state `model-profile-picker-geometry` checks the draft with
    None checked, so no state measures a picker whose lowest line is Browse or a status line.

## Design choices (and why)

1. **Show the panel's starting state from the 202 itself.** The page already knows the name and the
   repo it sent, and a new job has no bytes yet. So the panel shows at once the same starting state
   48.11 shows for a read with `total` 0. The first read then replaces it. Rejected: holding the
   focus until the read answers, which delays the feedback for the user's own action.
2. **Make the sidecar lines part of the quant group.** They describe the picked quant, so they sit in
   the group's control column and the group names them in its `aria-describedby`
   ([1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)). A folder means nothing to the
   reader, so the drafter line gives the base name only.
3. **Move the status after the buttons**, as `fe/DESIGN.md` "Create form in place" already says.
   Nothing then moves under the pointer. Rejected: a reserved min-height for the empty status line,
   which would add a size to the guard `HearthTokens.test.ts` H1a.12 and leave empty space.
4. **Draw the bar on the card surface with a visible track.** The panel takes the table card's
   surface (`--bg`, `--radius-card`, a transparent border that forced colours draw), so the page's
   two blocks read as one family. The track is a filled `--line` band, and the fill is `--accent`.
   - Measured by injection in all three engines, in both themes, determinate and indeterminate.
   - Firefox paints an indeterminate bar with `appearance: none` as a full accent bar, which reads as
     100 %. So the indeterminate bar shows the track alone, and the figures line still says "Waiting
     for the first bytes…".
   - The track is a **preference**: [1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast) is
     already met by the figures line.
5. **Scroll the picker's box to the top, then focus**, so a refusal shows its reason, its control and
   its error together ([3.3.1](https://www.w3.org/TR/WCAG22/#error-identification),
   [2.4.11](https://www.w3.org/TR/WCAG22/#focus-not-obscured-minimum) kept). The same rule holds for
   every refusal that focuses a control inside a `div.source-picker`.
6. **Shorter held-key lines.** Each line says what Save does and what to pick, and the key keeps its
   `key = value` form. The "model profiles no longer hold" explanation stays in the main notice
   (`model-source-download`, `model-source-other`) and in the Models page's create. Measured by text
   injection: 4 and 3 lines at 1280 px, 7 and 5 at 320 px (the long URL alone takes 2 to 3 lines
   at 320 px).

---

## 50. Criteria

### A. The create and the Download panel (Models list)

50.1 **The panel shows the start at once.** On the 202 of `POST /api/downloads`, before any
     `GET /api/downloads` answers, the panel is in the page with:
     - its `h2` `downloads-title`;
     - the status paragraph with `download-running`, filled with the trimmed Name and the repo `R` the
       request sent;
     - an indeterminate `<progress>` (no `value`), named by that paragraph;
     - the figures line `download-progress-starting`;
     - the button `download-cancel`, which acts on the 202's `job`.

     The focus goes to the `h2`, as 48.4 says. The first read's answer then replaces this state by the
     rules of 48.10 to 48.18. Check: a test holds the read and reads the panel's text before it
     answers.

50.2 **The sidecar lines are in the quant group.**
     - Placement: while a quant is picked, the lines of 48.3 render inside the quants fieldset
       (`fieldset.hf-quants`), after its last radio label, each a `p.muted` with `flex-basis: 100%`
       and `overflow-wrap: anywhere`.
     - Description: the fieldset's `aria-describedby` names them, in the order mmproj then drafter.
     - Geometry (UX check): at 1280 px the left x of each line equals the left x of the first quant
       label within 1 px. At 320 px nothing scrolls sideways.

50.3 **The drafter line names the base name.** `download-with-drafter`'s second argument is the drafter
     file's base name, the text after the last `/` (`fileBaseName`, `ModelSource.tsx`), for example
     `gemma-3-1b-it-MTP-Q8_0.gguf` for `mtp/gemma-3-1b-it-MTP-Q8_0.gguf`. The projector line keeps
     what it shows today.

50.4 **Create and Cancel stay still.** In the New model profile form, the status line
     (`p.save-status`), the alert and the Sign in button come after `div.save-actions`, in that order.
     - Test: in the DOM, the actions come before the status line.
     - UX check: at 1280 and 320 px, the page y of Create and of Cancel is the same (within 1 px)
       before Create is pressed and while the POST is held.

50.5 **The panel is on the card surface.** `section.download-panel` has:
     - `background: var(--bg)`;
     - `border-radius: var(--radius-card)`;
     - a 1px transparent border instead of `--line`.

     Padding and margins are unchanged. UX check: its computed background equals that of
     `main .table-scroll`, in light and dark.

50.6 **The bar has a visible track.** The panel's `<progress>` is drawn with:
     - `appearance: none` and no border;
     - a fully rounded shape;
     - a `--line` track (the element's background and its `::-webkit-progress-bar`);
     - an `--accent` fill (`::-webkit-progress-value`, `::-moz-progress-bar`);
     - when indeterminate (`progress:indeterminate`), a transparent `::-moz-progress-bar`, so the
       bar shows the track alone.

     UX check, in all three engines and both themes: on `downloads=running` the bar's pixels inside
     its box include both the track colour and the accent; on `downloads=starting` they show no
     accent. Under forced colours the bar stays visible (axe and a screenshot in the review).

### B. The model profile page (Assets card)

50.7 **A refusal shows its reason.** When a save refusal moves the focus to a control inside a
     `div.source-picker` (49.5's empty Model file, an optional picker's mark, a clash line), the page
     first scrolls that box so its top is in view (`scrollIntoView({block: 'start'})` on the box),
     then focuses the control with `preventScroll`.
     - UX check in all three engines at 1280 and 320 px: on `main=repo&projector=url&draft=repo`
       with only Jinja edited, after Save, the notice's top is at y 0 or more.
     - Same state: the focused combobox's box, focus ring included, lies between y 0 and the top of
       the Save bar.

50.8 **Shorter held-key lines.** The two strings of section 2 replace today's texts.
     - Each is at most 4 lines at 1280 px on the stub's values. Measured: 4 for the projector's
       84-character URL, 3 for the draft.
     - Each still sits in its group's `aria-describedby` (49.6, 49.7).

50.9 **Room above the held-key notice.** A `p.notice` that opens a `div.source-picker` has
     `margin-top: var(--space-3)`. UX check at 1280 and 320 px: the notice's top is 12 px (within
     1 px) under the bottom of the `dl.assets` before the box.

50.10 **The bar reaches a filled status line.** While a changed `div.source-picker`'s own status line
      (`p[role='status']`) holds text, the box's changed bar ends at that line's bottom (within 1 px).
      An empty status line keeps today's `--space-3` inset. Suggested rule:
      `.source-picker.changed:has(> p[role='status']:not(:empty))::before { inset-block-end: 0 }`.

50.11 **A geometry state with a picked drafter.** A new UX state, `model-profile-picker-drafter`
      (probe `picker-geometry`, `set: 'session=admin'`), opens the Assets card and picks in the Draft
      model's combobox a drafter file of the stub's folder other than the saved draft. The box is then
      marked changed, its lowest lines being Browse and its filled status line. The probe's DL1.3 check
      passes at 1280 and 320 px, light and dark: the bar starts at the legend and ends at the lowest
      visible line.

50.12 **Nothing else moves.** Every other UX check state still passes, and so do the tests of briefs
      48 and 49, except those 50.1, 50.2, 50.4 and 50.8 rewrite. The tester names them:
      - `Downloads48a` for 48.3 and 48.4;
      - `NoHf49` for 49.6 and 49.7's text;
      - `ModelProfilesNew4` if it pins the status line's position.

**Focus order** in the create form becomes: the fields, Create, Cancel, then the Sign in button when
the alert offers one ([2.4.3](https://www.w3.org/TR/WCAG22/#focus-order)). Elsewhere it is unchanged.

**Screen reader**: unchanged, except that the quant group now also reads the sidecar lines as its
description (50.2), and the panel's status paragraph is announced once, from the 202, instead of
after the first read (50.1).

## 2. Strings (`fe/src/strings/en_US.json`)

Changed:

| Key | English |
|---|---|
| `mmproj-download-dropped` | Save removes the download mmproj-url = {0}. Pick a projector file to keep a projector. |
| `draft-download-dropped` | Save removes the download hf-repo-draft = {0} and its file. Pick a drafter file to keep a draft model. |

No key is added or retired.

## 3. UX check (`fe/ux/check.js`, stub `fe/ux/stub.py`)

- **New**:
  - `model-profile-picker-drafter` (50.11);
  - `model-profiles-create-sending`, which holds `POST /api/downloads` and measures Create and
    Cancel (50.4), using the stub's held reads or a route;
  - `model-profiles-create-started`, which answers the 202 and holds the first `GET /api/downloads`,
    expecting `section.download-panel progress:not([value])` and the Cancel button (50.1).
- **Extended**:
  - `model-profiles-download-running` and `-starting` measure the panel's background and the bar's
    pixels (50.5, 50.6);
  - `model-profile-download-held` measures the notice's gap (50.9) and the two lines' heights
    (50.8), and runs the refused save (50.7).

## 4. Out of scope

- The reviewer's code notes on CM7a-d and CM7e (PLAN's CM7f list): another slice.
- The other create forms (server profile, instance, instance profile): the status-after-buttons order
  is checked only on the New model profile form here.
- An animated indeterminate bar: the figures line says it is waiting (2.3.3 does not apply to a
  static track).

## Assumptions (the user is asleep: the recommended option taken)

1. **The 202 means the job is listed.** The manager lists the job before it answers 202 (CM3
   `start_download` registers it before returning). So the first read finds the job 50.1 showed and
   never turns it into `download-gone`. If a read misses it, 48.18's gone rule applies as today.
2. **The held-key lines leave the "why" to the notice.** They drop "which model profiles no longer
   hold": the main notice says it when `hf-repo` is held, and a lone `mmproj-url` or `hf-repo-draft`
   is a hand edit (CM5 removed them on this node).
3. **One scroll rule.** 50.7's scroll applies to every focus inside a picker box after a refusal,
   not only 49.5's, so the rule stays one rule.
