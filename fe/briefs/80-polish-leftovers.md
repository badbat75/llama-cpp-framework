# Brief 80: four recorded polish leftovers (13e, 13f, brief 47)

Four preferences recorded in PLAN.md and left for a polish slice, each here as a
numbered criterion the tester turns into a test. None is a requirement: all four
are the designer's recorded advice (user preferences), so each names its source
and what it changes. No bff or manager change, no new strings, no API change, no
DESIGN.md amendment (the one recorded decision this brief rules on, 80.4b, is
ruled keep, so DESIGN.md 1226 stands).

Sources:

- PLAN.md 13e (line 100): brief 54's design advice, two preferences, criterion
  80.4a (the clash value's break points) and 80.4b (Browse beside its combobox).
- PLAN.md 13f (line 113): the GL2 leftover, criterion 80.1, and brief 63's two
  stale-state preferences, criteria 80.2a and 80.2b.
- PLAN.md line 118: brief 47's leftover, the Save bar's `save-invalid` line
  staying after no field is marked, criterion 80.3.

Conventions: criterion ids are `80.<n>`; `fe/src` and `fe/ux` carry no other
`80.` id (the only `80.` hits there are the driver version `580.95.05`). No
em-dashes. English only. Every text named is an existing key of
`fe/src/strings/en_US.json`; this slice adds none.

## 80.1 The gateway poll's change sentence hides visually while its note shows

**Where.** Settings > Gateway, under the Switch (`fe/src/SettingsGateway.tsx`,
`#settings-gateway-status` and `#settings-gateway-note`).

**What the user sees today.** When the poll (every 5 s) sees a settled change and
a unit note also applies, two lines stack under the Switch: the status sentence
"State changed: the switch is {0}, the gateway is {1}."
(`settings-gateway-changed`, `role="status"`) and the note "It was started outside
this page: ..." (`settings-gateway-started-by-hand`). They say nearly the same
thing, and at 320 px the pair runs to about five lines.

**What changes.** When both are present at once, the status sentence takes the
`.visually-hidden` class (`fe/src/index.css`): it leaves the visual flow, the note
is the line the eye reads, and the sentence stays in the accessibility tree, so
`role="status"` still announces it once. When only one is present (only the status
after the user's own toggle, or only a note), each renders as today. The note is
not a live region and stays unannounced; the announcement is the status
sentence's, as now.

**Strings (existing, unchanged).**

- `settings-gateway-changed`: "State changed: the switch is {0}, the gateway is
  {1}." (`{0}` the boot word `instances-boot-on` / `instances-boot-off`, `{1}` the
  state word).
- `settings-gateway-started-by-hand`: "It was started outside this page: it runs
  now but does not start with the system."
- `settings-gateway-stopped-by-hand`: "It was stopped outside this page: it starts
  again with the system."
- `settings-gateway-failed-note`: "The gateway has failed and is not running. Its
  journal on the server says why (journalctl -u private-ai-gateway). Fix the
  cause, then switch it off and on again."

**Accessibility.** The sentence stays perceivable to a screen reader:
[4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages), the live
region keeps announcing a change that is visually hidden. Hiding it visually
removes no information from any user.

**Keyboard and focus.** No focus moves; neither line is a Tab stop, and the
Switch's focus is unaffected.

**What a screen reader announces.** The status sentence, once, as today
(`role="status"`, polite). The note is not announced on its own, as today.

**Test.** A unit test that puts the page in the state where the poll's change
sentence and a note are both set (the tester picks the setup, e.g. a stub unit
that changes outside while the note applies) and pins: `#settings-gateway-status`
carries `.visually-hidden`, its text is still `settings-gateway-changed`, and
`#settings-gateway-note` is visible with the note's text. A second case pins that
with only the status and no note the status is NOT hidden. A UX-check state is
optional.

**Out of scope.** The note's own visibility rule (brief 59 GL.6) and the poll's
cadence are unchanged; only the two lines' joint showing changes.

## 80.2 While the stale-state line shows, the state it doubts reads as doubtful

Two preferences from brief 63 (PLAN.md 13f), both while the Stale state line
(DESIGN.md 5.2) shows on a polled page. The line itself, its show and clear rule,
and its announcement are unchanged by both.

### 80.2a The state word and dot take the muted "inactive" look

**Where.** Settings > Gateway (`#settings-gateway-state`, the `StateShape` dot and
the state word) and the instance page (`.instance-state`, the same pair),
`fe/src/StateBadge.tsx`.

**What changes.** While the Stale state line shows, the state word ("Running",
"Stopped", ...) and its dot draw in `--muted`, the sheet's inactive colour
(DESIGN.md 5.2 "Inactive"; `.ot-add.inactive` uses `color: var(--muted)`), so a
value the page can no longer read looks doubtful beside the line that says so.
When the line clears at the next good answer, the pair returns to the state's own
colour. The word keeps its text and the dot stays `aria-hidden`, so nothing about
the announcement changes.

**Strings (existing).** `instance-state-active` "Running", `instance-state-inactive`
"Stopped" (and the `instance-state-*` family); the line itself `stale-state`:
"Could not read the state since {0}: what this page shows may be out of date."

**Accessibility.** The muted word still meets
[1.4.3 Contrast (Minimum)](https://www.w3.org/TR/WCAG22/#contrast-minimum):
`--muted` is 5.55:1 light and 6.45:1 dark (DESIGN.md 5.1), over AA's 4.5:1. The
state is never carried by colour alone: the word is text and the dot is
`aria-hidden`, so [1.4.1 Use of Colour](https://www.w3.org/TR/WCAG22/#use-of-color)
holds while muted.

**Keyboard and focus.** No focus moves; the state word and dot are not Tab stops.

**What a screen reader announces.** The state word as text, as today. The dot is
`aria-hidden` and is not announced, as today. Muting changes no announcement.

**Test.** A unit test, or the UX states `settings-gateway-stale` and
`instance-stale` (`fe/ux/check.js` already drives them): while `.stale-state`
holds the Notice, the state word's computed colour is `--muted` and the dot's too;
after the good answer clears the line, the colour is the state's own again.

**Out of scope.** The state word's text, the dot's shape, and the line's show and
clear rule (brief 63) are unchanged. A state that is natively muted (Stopped) does
not change appearance while stale; the line still shows.

### 80.2b The instance page's stale Notice stops stretching across the header

**Where.** The instance page's `StaleLine` (`.instance-header .stale-state
.notice`), which today fills the header's width (measured 880 px at 1280 px, one
sparse line).

**What changes.** The Notice takes the hints' reading width,
`max-width: min(16rem, 100vw - 16px)`, the width the field hints read at
(`.hint-tip`, `fe/src/index.css`), so the boxed warning matches the page's other
small text instead of running the header's full width. Measured consequence
(Chromium, the real built CSS): the `16rem` term caps the Notice at 256 px, so it
wraps to about four lines at 1280 px (against the 880 px header) and at 320 px (it
fits the 288 px header with no sideways scroll); the `100vw - 16px` term (304 px at
a 320 px viewport) binds only below a 272 px viewport. This is a preference with a
visible trade-off; see question 1 below.

**Strings (existing).** `stale-state` (quoted under 80.2a).

**Accessibility.** The cap never overflows: `min(16rem, 100vw - 16px)` is always
below the viewport width, so at any width, 320 px included (where the box is 256 px,
the `16rem` term binding), it stays inside it,
[1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow). The cap is in `rem`, so it
scales with the text,
[1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text). The announcement
is unchanged (the `role="status"` region, said once per stale period).

**Keyboard and focus.** No focus moves; the Notice is not a Tab stop.

**What a screen reader announces.** The Notice once per stale period, as today.

**Test.** A UX-check state on the instance page with the stale Notice (extend
`instance-stale`): the `.notice` bounding box is at most `min(16rem, 100vw - 16px)`
wide at 1280 px and at 320 px, and the page has no sideways scroll
(`scrollWidth <= clientWidth`) at 320 px.

**Out of scope.** The Gateway page's stale Notice (under the Switch, already
narrow) and the Download and Hugging Face Waiting panels are unchanged; only the
instance page's Notice is capped.

## 80.3 The Save bar's "correct the marked fields" line lives only while a field is marked

**Where.** The three Save-bar pages that set `save-invalid`: the server profile
form (`fe/src/ServerForm.tsx` `save()`), the model profile page, and the instance
profile's model entry (the last two via the shared `SaveBar` / `useSaveAlert`).

**What the user sees today.** A save the client checks refuse marks each failing
field and shows "Not saved: correct the marked fields." (`save-invalid`, the bar's
`role="alert"`). The line then stays after the marks are gone: correct the fields
(each mark clears as you type) and the form is still dirty, so the 198b rule
(`fe/src/SaveBar.tsx`, an alert with no answer button goes only with a clean form)
leaves the line up though no field is marked. It speaks of marks that are not
there.

**What changes.** The line shows only while at least one field carries a mark, and
it clears when the last mark clears, whether the mark cleared by an edit, by
Discard, or by a save that then succeeds. The 198b rule (goes with a clean form)
and the alerts with an answer button (they stay) are unchanged; this adds the
marked-fields condition to `save-invalid` alone.

**Strings (existing).** `save-invalid`: "Not saved: correct the marked fields."
The field marks keep their own texts (`field-error-number` and the rest).

**Accessibility.** The bar's alert is `role="alert"`; when it shows it is
announced, and the field marks are the identified errors,
[3.3.1 Error Identification](https://www.w3.org/TR/WCAG22/#error-identification).
Removing the line when the last mark clears keeps the alert and the marks telling
one true story; [4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)
is unaffected (the alert announces on show, as now).

**Keyboard and focus.** A refused save still focuses the first marked field
(unchanged). When the line clears, focus is not moved.

**What a screen reader announces.** The alert on show, as today. The field marks
are announced through their own fields. When the marks clear, the fields' errors
clear with them; the line's removal is not announced (an `alert` announces on
add, not on remove).

**Test.** Unit tests, one behaviour each:

- A refused save marks the fields and shows the line (pins ServerSave 1b.31,
  unchanged).
- After a refused save, editing until no field is marked clears the line while the
  form is still dirty. (The fix.)
- After marks are set, a save that succeeds leaves no line.
- Discard clears the marks and the line (pins 198d, unchanged).

Repeat the marked-fields cases on the model profile page and the instance profile's
model entry if 80.3's scope is all three pages (see question 2); the coordinator
scoped this slice to the server profile page.

**Out of scope.** The 409 "changed elsewhere" alert with its Reload button, the
session alerts with Sign in, and the client-check refusal's focus on the first
marked field are unchanged.

## 80.4 The clash value breaks at its separators; Browse stays under its combobox

### 80.4a The "Changed elsewhere to ..." value breaks after `/`, `-`, `_` and `=`

**Where.** `ElsewhereValue` (`fe/src/Field.tsx`), the value inside the line
"Changed elsewhere to {0}." shown under a control another writer changed.

**What changes.** The value (`<span class="mono">`) keeps `overflow-wrap: anywhere`
(`fe/src/index.css`) as the fallback and gains a `<wbr>` after each `/`, `-`, `_`
and `=`, so a long value breaks at its separators instead of mid-word. Verified by
measurement in all three engines (Chromium, Firefox, WebKit, the real built CSS):
with the `<wbr>`s the segments between separators become the break units and the
value breaks there; `anywhere` stays the fallback that breaks mid-segment when one
segment is longer than the line, and still drives the min-content shrink. The
separators are `/`, `-`, `_`, `=` (the earlier note's comma was a transcription
error).

**Strings (existing).** `field-changed-elsewhere`: "Changed elsewhere to {0}." and
`field-changed-elsewhere-unset`: "Changed elsewhere: removed, so the default
applies."

**Accessibility.** The value still reflows with no sideways scroll at 320 px,
[1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow); `anywhere` is kept so a
single long segment still breaks. The `<wbr>` is a break hint only and is not
announced, so the screen reader hears the value as one run, as now.

**Keyboard and focus.** No focus moves; the line is not a Tab stop (its "Use this
value" button is, unchanged).

**What a screen reader announces.** The value as one run of text, as today; the
`<wbr>` is not announced.

**Test.** A unit test rendering `ElsewhereValue` with a value of separators and
segments pins a `<wbr>` after each `/`, `-`, `_` and `=` and none elsewhere; a
UX-check state (or the measurement script) pins that at 320 px the value wraps at a
separator and the page has no sideways scroll.

**Out of scope.** The line's wording, its `--muted` colour and its "Use this
value" button are unchanged; only where a long value breaks changes.

### 80.4b Ruled: Browse stays under its combobox (no change)

**The recorded advice.** PLAN.md 13e leaves brief 54's preference to put the model
page's Browse button beside its combobox from 1024 px. **Ruling: keep Browse under
the combobox at every width; do not move it beside.** No DESIGN.md amendment: the
decision at DESIGN.md 1226 stands.

**The measurement behind it** (the real built page, state `model-profile-pickers`,
1024 and 1280 px): the control column is 382 px at 1024 px and 358 px at 1280 px,
and the combobox fills it; the Browse button is 117 px. Placed beside, the combobox
would shrink to about 253 px / 229 px, losing 129 px (about 34 %) of its width for
a secondary button, and it would break the symmetry with the Hugging Face Search
button that sits under its repo field (DESIGN.md 1226-1228, brief 39 decision 5).
Under, the combobox keeps the column and the two pickers read alike.

**Strings (existing).** `file-browse`: "Browse".

**Test.** A regression guard only: a UX-check state (extend `model-profile-pickers`
or `model-profile-picker-geometry`) or a unit test pinning that the Browse button
is on its own line under the combobox at 1024 and 1280 px, not beside it. No
behaviour changes.

**Out of scope.** The Browse dialog, the combobox and the Hugging Face picker are
unchanged.

## Coordinator decisions (the user is asleep, decisions delegated overnight, 2026-12-13)

The two questions the designer left open, decided by the coordinator:

1. **80.2b's width: keep the hints' reading width (`min(16rem, 100vw - 16px)`).**
   The recorded leftover's stated goal is that the Notice matches the page's other
   small text instead of running the header's width, so consistency is the goal;
   the measured four lines at 1280 px are acceptable for a transient warning and
   the cap keeps 320 px inside the viewport with no sideways scroll. `fit-content`
   is not taken. If the designer's post-coder review finds four lines reads too
   tall on the real page, that is a follow-up, not a change to this criterion.
2. **80.3's scope: all three Save-bar pages.** The `save-invalid` rule (the line
   lives only while a field is marked) applies to the server profile form, the
   model profile page and the instance profile's model entry, because the `SaveBar`
   / `useSaveAlert` is shared and one behaviour everywhere avoids the same stale
   line lingering on two pages. The tester repeats the marked-fields cases on all
   three.

## Lesson for the playbook

A recorded preference that names a width (e.g. "the hints' reading width") must be
resolved to the concrete value and measured in the real built page before it
becomes a criterion: the named 16rem cap wraps the instance Notice to four lines,
which the advice did not anticipate. A measurement script that injects DOM into
the built page must use DOM APIs, not `innerHTML`: the page enforces Trusted
Types.