# Brief 79: each GPU's live memory in its own block (LM6)

Criteria are numbered **NM.n**; test names cite them so (`NM.4`). No `NM.` id exists in `fe/src` or
`fe/ux` (grep `NM\.[0-9]`, 2026-12-13). One slice of the tester's size: NM.1 to NM.12, web only
(`fe/src`, `fe/ux`). No bff change: every figure comes from the replies the page reads today.

The user's go-ahead (`PLAN.md`, "Left for 2.99.6", LM6) is for the three points of the designer's advice
on brief 52: (1) each GPU card's live meter sits inside its GPUs block, with no separate row for it in
live mode; (2) the text next to the bar matches the bar: "used of total"; (3) one read-failed sentence
instead of two.

---

## 0. What exists (main at a4bfe433, rendered 2026-12-13 with `fe/ux/stub.py`)

- **The page's order** (`fe/src/NodePage.tsx` 1093 to 1219): `h1`, Read at, Read again and Copy this
  page, the host list, **Usage** (brief 70: Updated at and the Live updates switch, the Stale line, CPU
  load, System memory, then the GPU part), **Usage history**, **Hugging Face account**, **Engines**,
  **GPUs** (`GpuSection`, 231: one `h3` "GPU n: name" and one `dl.assets` per `/api/node` row: Vendor,
  PCI address, Driver, Vulkan driver).
- **The GPU part of Usage** (`UsageGpus`, ~520): *live* when any card of the newest
  `GET /api/node/metrics` sample has a reading: one `div.memory-row` per card (`UsageGpuRow`, ~401),
  labelled "GPU n: name (pci)" by the `/api/node` row with the same PCI address, else
  `node-usage-gpu-pci` "GPU at {pci}"; otherwise *probe*: `ProbePart` (~478), the engine probe's rows
  (`MemoryRow`, 287, labelled "ROCm1: name").
- **What a user sees** at 1280 px, `node=live&metrics=live`: each card is named twice, once in Usage
  (y 589 to 790) and once as its `h3` under GPUs (y 2098 to 2548), 1500 px apart with the history,
  Hugging Face and Engines between. The text says "2524 MiB free of 32624 MiB" beside a bar filled to
  93 %: the bar shows used, the words free. In `node=readfailed&probe=node` two sentences in a row say
  the same thing: "The cards' memory could not be read live, so the engine's probe is shown." then
  "Measured by the engine's probe at Nov 20, 2026, 10:14 AM: not a live reading."
- **`node-gpu-memory`** ("{0} MiB free of {1} MiB") is used by `NodePage.tsx` only (RAM row, live card
  rows, probe rows; grep 2026-12-13). `NodeHistory.tsx` uses the `node-gpu-memory-host` labels, and
  this brief does not touch it.
- **`pai`** shows no live per-card memory: the web is first. Units stay MiB (briefs 23, 52, 70).

## 1. Design choices (and why)

1. **The GPUs section moves up, right after Usage** (question 1). A card's live memory belongs in its
   block (the user's point 1), and the live figures are what this page is opened for most (brief 70
   choice 1). Left at the page's end, the meters would sit 1500 px under the Updated line and the Live
   updates switch that govern them. Right after Usage, the switch, the Stale line and every live meter
   are on one screen at 1280 px, and the history charts of each card follow the cards. New order:
   host list, Usage, GPUs, Usage history, Hugging Face account, Engines.
2. **Memory is the first row of the card's value list**, a term "Memory" and, as its value, the text
   and the meter. It reads as one more fact of the card, at the same leading as Vendor and Driver, so
   the block gains one row and a bar, not a second heading. First, because it is the one that changes.
   The meter is named by the card's `h3` and the term ("GPU 2: AMD Radeon AI PRO R9700 Memory"), so
   it needs no PCI address in its label: the number tells two identical cards apart, as their
   headings do ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels)).
3. **Only what has a block moves.** A card of the sample whose PCI address matches no `/api/node` row
   (or `gpus` `null`, the manager down) has no block to go to, so it stays a Usage row labelled "GPU at
   {pci}" (MT.6). The probe's rows are keyed by backend id (ROCm1), not PCI address, so probe mode stays
   in Usage unchanged: the original advice already said the fallback keeps its own place.
4. **"Used of total" everywhere a bar shows memory**: the GPU rows, the RAM row and the probe's rows,
   so the page never says free beside a bar of used. The meter's `aria-valuetext` is the same text, as
   the CPU row already does (MT.4), so a screen reader hears the words, not a bare number.
5. **One sentence when the live read failed**: it says both that the live read failed and where the
   figures come from, with the probe's moment. The two-sentence form goes.

## 2. Strings (`fe/src/strings/en_US.json`)

New keys:

| Key | English |
| --- | --- |
| `node-memory-used` | `{0} MiB used of {1} MiB` |
| `node-gpu-memory-label` | `Memory` |
| `node-gpu-memory-probed-read-failed` | `The cards' memory could not be read live, so these are the engine's probe figures from {0}.` |

Removed: `node-gpu-memory` ("{0} MiB free of {1} MiB": its last user goes; `strings.test.ts` checks
that no key is left unused).

Reused unchanged: `node-gpu-memory-no-source`, `node-gpu-memory-read-failed`,
`node-gpu-memory-live-failed` (now only when the probe has no moment, NM.7), `node-gpu-memory-probed`,
`node-gpu-memory-host`, `node-gpu-memory-host-unnamed` (the history charts), `node-usage-gpu-pci`,
`node-gpus`, `node-gpu-title`, `node-gpu-title-unnamed`, `node-usage-*`.

## 3. Criteria

- **NM.1 Order.** On a loaded page (node read not failed), the `h2`s come in this order: `node-usage-title`,
  `node-gpus`, `node-history-title` (when shown, MT.24), the Hugging Face account's, `node-engines`.
  The GPUs `h2` and its content (`GpuSection`, AN.13's sentences included) move as one; nothing else
  in them changes but NM.2 and NM.3.
- **NM.2 A card with a reading, in its block.** When the section is live (MT.6's rule: any card of the
  newest sample has a reading) and a card's `pci` equals an `/api/node` row's `pci`, that row's
  `dl.assets` starts with `dt` `node-gpu-memory-label` and one `dd.memory-value` holding, in order, a
  `p` with `node-memory-used` (used clamped to 0..total, total) and a `role="meter"`:
  `aria-labelledby` the `h3`'s id then the `dt`'s id, `aria-valuemin` 0, `aria-valuemax` the total,
  `aria-valuenow` the clamped used, `aria-valuetext` the `p`'s text, its fill the same share. Vendor,
  PCI address, Driver and Vulkan driver follow as today. Example: total 32624, used 30100 reads "30100
  MiB used of 32624 MiB", fill 92.3 %.
- **NM.3 A card with a reason, in its block.** Same match, the card with no reading: `dt`
  `node-gpu-memory-label`, then one `dd.muted` with `node-gpu-memory-no-source` for `memory-no-source`
  and `node-gpu-memory-read-failed` for any other or missing reason; no meter, no `node-memory-used`.
- **NM.4 What stays in Usage in live mode.** No Usage row for a card that NM.2 or NM.3 placed in a
  block. A card whose `pci` matches no `/api/node` row, or every card when `gpus` is `null`, stays a
  `div.memory-row` after the RAM row as MT.6 (label `node-usage-gpu-pci`), its text `node-memory-used`
  and its meter as NM.6. An `/api/node` row with no card in the sample gets no Memory row.
- **NM.5 Not live.** In probe mode (MT.7), no sample yet (MT.8), unavailable (MT.9) and failed
  (MT.10), no block has a Memory row and Usage's GPU part is as today (but NM.6, NM.7). A poll that turns
  the section live adds the Memory rows and drops the probe rows; one that turns it back removes them
  (MT.7's reverse). A failed poll keeps the last Memory rows as it keeps the CPU and RAM figures, the
  Stale line saying so (MT.11).
- **NM.6 Used of total on every memory bar.** The RAM row, the unmatched card rows (NM.4) and the
  probe's rows (`MemoryRow`) show `node-memory-used`, and their meters carry `aria-valuetext` equal to
  that text. The probe's used is total minus free clamped to 0..total, as its meter already computes.
  Examples: RAM total 65536, used 4096 reads "4096 MiB used of 65536 MiB"; probe ROCm1 free 30100 of
  32624 reads "2524 MiB used of 32624 MiB". The CPU row is unchanged.
- **NM.7 One sentence for a failed live read.** In probe mode with at least one card
  `memory-read-failed` (MT.7) and a probe whose `probedAt` parses: one `p` with
  `node-gpu-memory-probed-read-failed`, `{0}` the same `time` element as the probe line (`datetime`
  `probedAt` as sent, text the page's `shown`), before the rows; neither `node-gpu-memory-live-failed`
  nor `node-gpu-memory-probed` shows. With `probedAt` `null` or unparseable: `node-gpu-memory-live-failed`
  alone. With no card `memory-read-failed`: `node-gpu-memory-probed` as today.
- **NM.8 Strings.** The three keys of section 2 exist with that English; `node-gpu-memory` is gone from
  `en_US.json` and from every source file; no em-dash in them.
- **NM.9 Keyboard and screen reader.** No new focusable element; the page's Tab order is unchanged
  (the GPUs section holds none). Each block meter's accessible name is "GPU n: name Memory" (NM.2) and
  its value text the visible text. A poll that changes a Memory row announces nothing, moves no focus
  and adds no live region (MT.11).
- **NM.10 Layout.** `dd.memory-value` is a column with `--space-1` between the text and the meter; its
  `p` has no margin; the meter spans the `dd`'s width. The class declares no size, so
  `fe/src/HearthTokens.test.ts` H1a.12 is unchanged. From 45em the `dt` "Memory" sits in the label
  column, its first line's centre on the text line's centre within 1 px; below 45em the term, the text
  and the meter stack. The `dl`'s gap to the next `h3` stays `.assets + h3`'s `--space-6`.
- **NM.11 Copy this page** copies what the page shows: each block's "Memory" row (its text, the meter
  has none) before Vendor, and the RAM and probe rows in their new words. `fe/src/CopyFacts17f.test.tsx`
  145 to 152 change to the used figures.
- **NM.12 UX check states** (`fe/ux/check.js`; the stub needs nothing new: `METRICS_CARDS` already sits
  at the rows' PCI addresses), each at 1280 and 320 px, light and dark, axe-core, no sideways scroll:
  - `node-gpu-memory-live` (`node=live&metrics=live`): `dl.assets [role="meter"]` count 3; `h2` order
    as NM.1 (`h2:has-text("GPUs")` present);
  - `node-gpu-memory-mixed` (`node=mixed&metrics=live`): `dl.assets [role="meter"]` count 1, `dd`
    with `node-gpu-memory-no-source` count 2;
  - `node-gpu-memory-read-failed` (`node=readfailed&probe=node&metrics=live`): a `p` holding the text of
    `node-gpu-memory-probed-read-failed` before `{0}`; `node-gpu-memory-live-failed` absent;
  - `node-gpu-memory` (probe mode): unchanged but its expected text reads `node-memory-used`'s words;
  - `node-long` (`metrics=long`): 34 meters as today, 32 of them in `dl.assets`, every block's text
    inside its column at 320 px and 200 % text.

Existing tests that change (the tester updates them, citing NM.n): `fe/src/NodeLive52.test.tsx` (52.4
to 52.6 rows now in the blocks, 270 to 282, 315, 469, 486), `fe/src/NodeUsage70.test.tsx` (MT.3 order,
MT.5 text 483 to 530, MT.6 rows, 1058 to 1062), `fe/src/NodeMemory24.test.tsx` (204 to 211: probe text
"used of"), `fe/src/CopyFacts17f.test.tsx` (NM.11), `fe/src/NodeLive52Ux.test.ts` (106, 125, 151: the
states' new expectations), and any test that reads the `h2` order (`NodePage.test.tsx` 117, 172,
`NodeMemory24.test.tsx` 177, 235, 279).

## 4. Accessibility (WCAG 2.2 AA)

- Name, role, value: each meter is named by its card and the term and carries its value as text
  ([4.1.2](https://www.w3.org/TR/WCAG22/#name-role-value)); the figures are also visible text, so the
  bar's colour is never the only carrier ([1.4.1](https://www.w3.org/TR/WCAG22/#use-of-color),
  [1.3.1](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- The visible words and the bar now say the same quantity (used), so a sighted user and a screen reader
  user get one figure, not two (preference: no WCAG criterion requires it).
- Headings and order: the move keeps one `h2` per section and one `h3` per card
  ([2.4.6](https://www.w3.org/TR/WCAG22/#headings-and-labels),
  [1.3.2](https://www.w3.org/TR/WCAG22/#meaningful-sequence)).
- The meter keeps 24 A5.2's colours, 3:1 fill against track
  ([1.4.11](https://www.w3.org/TR/WCAG22/#non-text-contrast)); the muted reason keeps 4.5:1
  ([1.4.3](https://www.w3.org/TR/WCAG22/#contrast-minimum)).
- The meters in the blocks are paused by the same Live updates switch
  ([2.2.2](https://www.w3.org/TR/WCAG22/#pause-stop-hide)); the poll announces nothing
  ([4.1.3](https://www.w3.org/TR/WCAG22/#status-messages): no status message is needed for a figure
  nobody asked for).
- 320 px and 200 % text: the term, the text and the meter stack in the block, no sideways scroll
  ([1.4.10](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4](https://www.w3.org/TR/WCAG22/#resize-text)).

## 5. Out of scope

- The Usage history charts' labels (they keep the PCI address); `GpuSplit.tsx`, `ServerForm.tsx` and the
  probe's figures there.
- The failed and unavailable views' two lines ("The live figures could not be read." then the probe
  line): they say two different things (CPU and RAM failed; where the GPU figures come from), so they
  stay.
- GiB beside MiB, a free figure, a per-card note for the iGPU's carve-out.
- Tying a probe row (ROCm1) to a card's block.

## 6. Questions only the user can answer (recommended option taken)

1. Move the GPUs section up to right after Usage, so the meters stay beside the Live updates switch?
   Taken: **yes** (choice 1). The other option keeps GPUs at the page's end, 1500 px under the switch.
2. Show only "used of total", or also the free figure ("30100 MiB used of 32624 MiB, 2524 free")?
   Taken: **used of total only**, as the advice the user accepted says; free is one subtraction away,
   and the history charts already speak of used.
