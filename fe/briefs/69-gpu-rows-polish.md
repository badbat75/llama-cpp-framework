# Brief 69: the entry's GPU rows under the CPU, and the field grid at 200 % page text (slices DV2d and FG1)

Two follow-ups from the designer's measured advice (`PLAN.md`, `DV2d (` and `FG1 (`):

- **DV2d**: on an instance profile's model entry (`#/profiles/instance/<id>/models/<model>`), under a
  server profile whose `Devices` is none (the CPU), the GPU rows show free memory with no as-of line,
  repeat the Notice on every row, and start the memory line under the checkbox instead of under the
  label's words. DV2c (9652f6c7) left these.
- **FG1**: with the page's text at 200 % (`html { font-size: 200% }`, as a user style sheet or a
  text-only zoom gives it) on a 1280 px window, the GPU list is 0 px wide in all three engines: the
  field grid's label column is `15.5rem` (496 px at that size), and its `45em` query does not move
  with the page's text, only with the browser's default text size (`fe/DESIGN.md` 4 Forms, the
  playbook pitfall on `em` queries).

Grounded in: `fe/src/GpuSplit.tsx` (`AsOfLine` ~426, `GpuFieldset`'s `cpu`, `outsideId`, the read's
lines ~671-806, `GpuRowItem`'s label ~1040-1075), `fe/src/InstanceProfileModelEntry.tsx`
(`limitedProbe` ~274: the list's probe is the node's, filtered to the set, with the node's
`probedAt`), `fe/src/index.css` (`.field` 45em ~2113, `.assets` 45em ~2392, `.gpu-label` ~2910),
`fe/DESIGN.md` 4 (Forms) and 5.2 (GPU list), brief 67 Parts C and E. `pai` has no GPU list with free
memory (no such text in `crates/core/strings/cli.toml`): the web is first, nothing to agree with.

Criterion ids: `69 DV.n` (DV2d) and `69 FG.n` (FG1); no test in `fe/src` or `fe/ux` uses either
prefix today.

Strings: **no new key and no changed text.** The keys in use stay: `model-profile-gpu-probed-at`
("Free memory as of {0}."), `model-profile-gpu-memory`, `model-profile-gpu-not-detected`
("(not detected)"), `instance-profile-entry-gpu-outside` ("(not among the server profile's GPUs)",
still shown under a server profile that names a set), `instance-profile-entry-gpu-outside-note-cpu`,
`instance-profile-entry-gpu-default-cpu`. The "exact wording" asked for the cpu suffix is no wording:
the suffix goes (DV.4), because under the CPU every row is outside, so the words tell no row from
another and the Notice or the default line above the list already says it once.

Overlap with 66b (Settings > Network, in progress): none in the components or the strings. Two shared
files: `fe/src/index.css` (69 edits the `.field` and `.assets` 45em rules and adds one rule after
`.gpu-label`; 66b edits the `.check-list` and `.devices-rows` rules above it, ~2716-2830: edit by hunk,
never rewrite the file) and `fe/ux/check.js` (69 adds one state, two expects, two probes and their
`PROBES` entries; 66b has uncommitted edits there: same). `fe/src/strings/en_US.json` is 66b's only;
69 does not touch it.

---

## Part A: DV2d, the GPU rows under the CPU server profile

What the user sees today under `devices=cpu`, entry CUDA0 and ROCm0 checked (measured, Chromium,
1280 px, `build/ux-review/69/dv2d-cpu-1280-today.png`): the Notice "The server profile runs on the CPU
only, so this model does too, whatever is checked here. Uncheck CUDA0, ROCm0 so this list matches what
runs.", then two rows "CUDA0 NVIDIA GeForce RTX 5080 (not among the server profile's GPUs)" and
"15.9 GiB, 14.8 GiB free" with no moment for that figure, the memory line starting 28 px left of the
words (at the checkbox's edge).

After: the Notice (or, with nothing checked, the default line), then "Free memory as of <moment>.",
then the rows "CUDA0 NVIDIA GeForce RTX 5080" with the memory line under "CUDA0".

- **69 DV.1** Under the CPU server profile (`Devices` none, any case), entry `device` CUDA0,ROCm0 and
  a node probe that answered with memory figures: the GPUs fieldset shows the as-of line
  (`model-profile-gpu-probed-at`, its `time` element's `dateTime` the NODE probe's `probedAt`), once,
  after the Notice and before `ul.gpu-rows`. The same with nothing checked but a row still listed
  (the user unchecked both): after the default line, before the list.
- **69 DV.2** The rule behind DV.1, in every server profile case (`set`, `all`, `cpu`; `unknown`
  included): whenever at least one row shows a memory line, the fieldset shows the as-of line with
  the node probe's moment. A parametrised test over the three `CASES` of `DevicesDV2c67.test.tsx`
  asserts it. Under `set`, `all` and `unknown` nothing else changes: the detecting, failed,
  none-found and no-probe lines show as today, and a probe that answered shows the as-of line as
  today.
- **69 DV.3** Under the CPU, the other read lines stay hidden (brief 67 Part C point 1): no
  `model-profile-gpu-detecting`, `-failed`, `-none-found`, `-no-probe`. While the node probe is
  pending or failed (no row shows memory) there is no as-of line either. `67 DB.2` (cpu, no device,
  no row, no as-of line) stays green unchanged.
- **69 DV.4** Under the CPU, no row's `span.gpu-label` carries the outside words: its text is
  exactly the id, a space and the product name ("CUDA0 NVIDIA GeForce RTX 5080"), checked, and after
  unchecking it.
- **69 DV.5** Under the CPU, an entry id the node probe answered without reads "(not detected)", as
  under every other case: entry `device` ROCm0,Gone0 gives "Gone0 (not detected)" (the probe
  answered, Gone0 not in it); a node probe that failed marks nothing.
- **69 DV.6** Under a server profile that names a set, nothing changes: an outside row still ends
  with `instance-profile-entry-gpu-outside`, checked or not (`67 DV.4`, `67 DB.3` stay green as
  guards).
- **69 DV.7** The memory line starts under the label's words: one top-level rule (not in an
  `@media`), right after `.gpu-label`:

  ```css
  .check-list.gpu-rows > li > p[id^='model-profile-gpu-memory-'] {
    padding-inline-start: calc(1.25rem + var(--space-2));
  }
  ```

  `1.25rem` is the checkbox (20 px at 16 px text, 40 px at 200 %) and `--space-2` the label's gap.
  Measured by injection (`build/ux-review/69/dv2d.js`): the memory text's left edge equals
  `span.gpu-label`'s left edge, 0.0 px off, in Chromium, Firefox and WebKit, at 1280 and 320 px,
  100 % and 200 % text, under `devices=cpu` and `devices=pick`, with no sideways scroll. Only the
  memory line moves: the Weight or Blocks group, slider, share and Move buttons keep the row's left
  edge, because the memory line describes the checkbox (it is in its `aria-describedby`) and belongs
  to the label, while the others are the row's own controls. A sheet test (as `67 DC.5` reads its
  rules) pins the selector and the declaration. No new class (the class freeze of `Reflow.test.ts`
  R1.8), no min-height or min-width (H1a.12 untouched).
- **69 DV.8** The amended tests: in `fe/src/InstanceProfileEntryDevices67.test.tsx`, "67 DV.4: the cpu
  answer marks a checked GPU with the outside words on its row" (~418) and "67 DB.1: cpu ... each
  labelled outside" (~440, its three `endsWith(OUTSIDE)` under cpu) become 69 DV.4: same rows, no
  outside words. Their titles say "amended by 69 DV.4".
- **69 DV.9** The comments say what the code does (a review point, no test): `GpuSplit.tsx` ~671-674
  ("Under the CPU server profile none of them shows ... reads no probe") says that under the CPU the
  read's lines stay hidden but the rows read the node's probe, so the as-of line shows when a row
  shows memory; ~621-626 and `GpuRowItem`'s `outside` prop doc say the outside words show under a
  set only.

Keyboard and focus: unchanged (no control added or removed; Tab goes box by box as today).
Screen reader: the as-of line is a plain paragraph, not live and not in the group's description, as
under a set today; each checkbox is named "CUDA0 NVIDIA GeForce RTX 5080" and described by its
memory line; the group is described by the Notice or the default line, so the CPU is said once, on
entering the group ([1.3.1 Info and Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships):
the relation is in the group's description; [2.4.6 Headings and Labels](https://www.w3.org/TR/WCAG22/#headings-and-labels):
the label says which GPU; repeating the group's sentence in every label is, as a preference, noise
read once per box). The memory figure now carries its moment, as it does under a set.

Out of scope: the CPU list's membership (the entry's ids only, brief 67 DB.1); the set case's words;
indenting the row's controls (advice 2 below).

## Part B: FG1, the field grid at 200 % page text

Measured (`build/ux-review/69/fg1.js`, the entry page, `html { font-size: 200% !important }` injected
with `bypassCSP: true`; the same figures in Chromium, Firefox and WebKit to the pixel):

| window | today: label / list | 69: label / list | sideways scroll today, 69 |
|---|---|---|---|
| 1280 (rail shown) | 496 / **0** | 172 / 194 | none, none |
| 960 | 496 / 70 | 262 / 304 | **993-994 px**, none |
| 720 | 496 / 126 | 287 / 335 | 721-722 px, none |
| 1280, 960, 720 at 100 % | 248 / 358, 318, 374 | unchanged, 0 px moved | none, none |

At 100 % the narrowest two-column field is 582 px (960 px window); 45 % of it is 262 px, over the
248 px column, so nothing moves at the default text size.

- **69 FG.1** The 45em `.field` rule's `grid-template-columns` is
  `minmax(0, min(15.5rem, 45%)) minmax(0, 1fr)`: the label column is 15.5rem unless that is more
  than 45 % of the field, so the control column keeps at least 55 % less the gap. `Reflow.test.ts`
  "19 LS1 review D1 as 32 L1.5 amends it" (~875) expects the new value; its title adds "and 69 FG.1".
  A grid track's percentage is of the grid container's content box
  ([CSS Grid 1, track sizing](https://www.w3.org/TR/css-grid-1/#track-sizing)).
- **69 FG.2** The 45em `.assets` rule takes the same value, so the value list's label column stays
  the fields' (17 U17e.9); `Reflow.test.ts` "17 U17e.9 as 32 L1.4 amends it" (~1749) expects it.
- **69 FG.3** Nothing else in the grid changes: still exactly one 45em block styles `.field`, the
  `.field > :not(.field-label) { grid-column: 2 }` rule and the label's `min-height` stay.
- **69 FG.4** The UX check proves it (Part C).

Why not the two alternatives named in `PLAN.md`:
- An `em` breakpoint is what the sheet has: `45em` is already the query, and an `em` query follows
  the browser's default text size, never the page's font size
  ([Media Queries 4, units](https://www.w3.org/TR/mediaqueries-4/#units)); with a real 32 px default
  the query is 1440 px and the 1280 px form is stacked, fine already. It cannot see a page-level 200 %.
- Stacking the field when its card is narrow (a container query) is the better layout at 1280 px and
  200 % (the list would get 382 px, not 194), but `container-type: inline-size` applies layout
  containment ([CSS Containment 3](https://www.w3.org/TR/css-contain-3/#container-type)), and a
  layout containment box is the containing block of its fixed descendants and a stacking context
  ([CSS Containment 1, 3.2](https://www.w3.org/TR/css-contain-1/#containment-layout)): on `.card` it
  would misplace every `.hint-tip` (position fixed, placed by script against the viewport) and put
  it under the sticky Save bar. It needs a wrapper without tips: advice 3 below.

Keyboard, focus and screen reader: unchanged. WCAG: [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text)
(no content or function lost at 200 %: today the list's checkboxes are 0 px wide) and
[1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow) (the 993 px scroll at 960 goes).

Out of scope: the rail's width at 200 % page text (advice 1); the 320 px text pass (single column,
already green).

## Part C: the UX check (`fe/ux/check.js`)

- **69 DV.10** State `instance-profile-entry-devices-cpu` gains, after its Notice expect:
  - `{ selector: '#model-profile-gpu-devices time' }` (the as-of line, 69 DV.1);
  - `{ selector: 'ul.gpu-rows span.gpu-label', text: S['instance-profile-entry-gpu-outside'], absent: true }`
    (69 DV.4);
  - `probe: 'gpu-memory-indent'`: a new probe; for every `ul.gpu-rows > li` with a
    `p[id^='model-profile-gpu-memory-']`, the line's content left (its left plus its computed
    `padding-left`) within 1 px of the row's `span.gpu-label` left; with no such row it reports
    "no GPU memory line on the page (69 DV.10)". Messages cite 69 DV.7.
- **69 FG.4** A new state `instance-profile-entry-gpus-200`: `set: 'session=admin'`, `hash: ENTRY`,
  `expect: [{ selector: '#page-heading', text: MODEL_PROFILE_ID }, { selector: '#model-profile-gpu-devices ul.gpu-rows' }]`,
  `probe: 'field-control-room'`. The probe returns nothing below 720 px (the grid is one column there);
  from 720 px it appends `<style>html { font-size: 200% !important }</style>`, waits
  `TEXT_SETTLE_MS`, reads `#model-profile-gpu-devices`'s width and its `ul.gpu-rows`'s width, reports
  a list narrower than 45 % of the fieldset ("the GPU list is N px in an M px field at 200 % text,
  W px window (69 FG.1)") and a `scrollWidth` over the window, then removes the style. Measured with
  the fix: 194 of 382 px (51 %) at 1280; today 0.
- Both new probes go into `PROBES`. The state adds one page per engine, width and theme (12 loads, a
  few seconds); no stub key is new.

## Advice beyond the brief, ranked by what it gives the user (unmeasured unless said)

1. **The rail at 200 % page text.** At 1280 px the jump-list rail keeps its `15rem` (480 px) plus
   40 px gap, so the cards get 432 px of a 1032 px main column (measured). A rail column of
   `min(15rem, 25%)` or a rail shown only when the card column keeps, say, 40rem, would give the
   form back about 250 px. Measure in three engines before a brief.
2. **Hang the whole row under the label.** With DV.7 the memory line hangs and the Weight, share and
   Move buttons do not; hanging all of them would leave the checkbox column clear and make each GPU
   read as one block (a preference). Costs 28 px at 320 px; needs `flex-basis` care on the wrapping
   row (`.check` has `flex-basis: 100%`).
3. **Stack the field when its card is narrow**, with a container on a new wrapper around a card's
   fields that holds no `.hint-tip` (or with the tips moved to `popover`, which escapes containment
   through the top layer): the list would get the card's full width at 200 % page text. A markup
   change across `Card.tsx`; its own slice.

## Questions only the user can answer

- Do you read the web UI with the page's text enlarged but the window's layout kept (Firefox's
  View > Zoom > Zoom Text Only, or a user style sheet)? If so, advice 1 and 3 are worth a slice soon;
  if you zoom the whole page (Ctrl +), the media queries already reflow and FG1 is the safety net.
