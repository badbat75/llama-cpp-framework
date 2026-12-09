# Brief 52: the node page shows each GPU's live VRAM (LM5)

Criteria are numbered **52.n**; test names cite them so (`52.4`). No `52.` id exists in `fe/src`
(grep, 2026-12-09). One slice of the tester's size: 52.1 to 52.12. The design is `ARCHITECTURE.md`
"Live GPU memory on the node page" (sections 3, 4 and slice 5); the user's choices of 2026-12-09 are
quoted there.

The bug: the memory section of `#/node` (`fe/src/NodePage.tsx` `MemorySection`, `MemoryRow`) draws the
engine probe's rows (`GET /api/node/devices`), whose free memory is the moment of the probe, cached for
the manager's life. A card in use (ROCm1 on this node) always reads as nearly empty, and Read again
re-reads the cache.

---

## 0. What exists (main at 6bafc416)

- **`GET /api/node`** (LM4, `fe/briefs/api-contract.md` "`GET /api/node`", `crates/bff/README.md`
  "The node"): each `gpus` row gains `memory` (`{"totalMib", "usedMib"}` or `null`) and
  `memoryReason` (`memory-no-source`, `memory-read-failed`, or `null`), exactly one of the two set;
  the reply gains `memoryReadAt` (UTC text in `probedAt`'s format, or `null` when no card has a
  reading, and in the partial reply of a manager that did not answer). The read leaves the session's
  idle deadline where it was. On Windows every row is `memory-no-source` (user, 2026-12-09); on Linux
  an amdgpu card has a reading, an NVIDIA, i915 or xe card `memory-no-source`.
- **`GET /api/node/devices`**: the probe's rows with `probedAt`, unchanged. The placement views
  (`GpuSplit.tsx`, `ServerForm.tsx`) keep reading it; this brief does not touch them.
- **The page today** (`NodePage.tsx`): reads both routes together at arrival and at **Read again**
  (the secondary button beside the `node-read-at` line, 23 A10.1, 24 A10.1), with the skeleton until
  both answered. The memory section (23 A5.1, revised): `h2` `node-gpu-memory-title`, the line
  `node-gpus-probed` ("As of {0}"), one block per probe row: the label `node-gpu-memory-device`
  ("{0}: {1}", id and name), the text `node-gpu-memory` ("{0} MiB free of {1} MiB") and a
  `role="meter"` named by the label. The CSS styles a row by `div:has(> [role='meter'])`
  (`fe/src/index.css` 2120 to 2133).
- **`fe/src/node.ts`** `gpuIn` does not read the three new fields yet.
- **`pai`** shows no live per-card memory on the node (its `vram-summary` "{0} GB ({1} free)" is the
  probe's, `crates/core/src/devices.rs` 50): the web is first. It keeps MiB, as brief 23 chose, so a
  figure can be checked against `mem_info_vram_used` and the probe, which are both in bytes or MiB.

## 1. Design choices (and why)

1. **The section has two modes, chosen by the node reply alone.** *Live* when at least one `gpus` row
   has a `memory` reading; otherwise *probe* (the fallback the user kept). No mix: in live mode no
   probe row is shown (the engine's view is a placement fact, `ARCHITECTURE.md` section 3); in probe
   mode no host row is shown.
2. **Live mode lists every host row, in the reply's order, numbered as the GPUs section above.** The
   label repeats that section's heading ("GPU 2: AMD Radeon AI PRO R9700") and adds the PCI address,
   so two identical cards read apart, a sighted user finds the card's block above by its number, and
   a screen reader user by the same words in the heading list (WCAG 2.4.6). A card with a reading gets
   the meter and "free of total"; a card with a reason gets one muted sentence and no meter, so a mixed
   node (amdgpu with NVIDIA) never shows a stale figure beside a live one.
3. **The iGPU is a row like any card.** Its total is its VRAM carve-out (2048 MiB on this node). The
   page cannot tell an integrated GPU from a card (no field says so), so it adds no note; out of
   scope.
4. **The section says once which kind of figure it shows.** Live: "Live reading at {time}". Probe:
   "Measured by the engine's probe at {time}: not a live reading." This replaces "As of {0}" on this
   page only, so nobody takes the probe's figure for the card's state now (user, 2026-12-09).
5. **The probe is read only when it is needed**: the page reads `/api/node` first and
   `/api/node/devices` only when that reply has no reading. A live node no longer waits for the
   probe, whose cold run takes up to 35 s (brief 14 GD1.3). Preference: the cost is one round trip
   more on a fallback node (Windows), where the probe is normally already cached.
6. **No timed polling; a silent re-read when the tab comes back.** A meter refreshed on a timer is
   "auto-updating information" presented beside other content, which WCAG 2.2.2 says needs a way to
   pause, stop or hide it, or to control the frequency; that is a control more for a value an
   administrator checks now and then. Instead: Read again (exists, now really live), and, while the
   section is live, one silent re-read of `/api/node` when the tab becomes visible again (the user who
   stopped an instance in a terminal comes back to the new figures). It asks nothing heavier than the
   arrival read: two sysfs files per amdgpu card, the Vulkan child at most once per 600 s
   (`ARCHITECTURE.md` section 5). A timed poll with a Pause is a question for the user (section 6).
7. **When an amdgpu card's read failed**, the probe fallback says why in one sentence before its time
   line, since `ARCHITECTURE.md` section 3 calls that case "worth a look".

## 2. Strings (`fe/src/strings/en_US.json`)

New keys:

| Key | English |
| --- | --- |
| `node-gpu-memory-host` | `GPU {0}: {1} ({2})` (number, name, PCI address) |
| `node-gpu-memory-host-unnamed` | `GPU {0} ({1})` (number, PCI address) |
| `node-gpu-memory-live` | `Live reading at {0}` |
| `node-gpu-memory-probed` | `Measured by the engine's probe at {0}: not a live reading.` |
| `node-gpu-memory-no-source` | `No live reading: this card's driver does not report its memory.` |
| `node-gpu-memory-read-failed` | `This card's memory could not be read.` |
| `node-gpu-memory-live-failed` | `The cards' memory could not be read live, so the engine's probe is shown.` |

Reused unchanged: `node-gpu-memory-title`, `node-gpu-memory`, `node-gpu-memory-device`,
`node-gpu-memory-none`, `node-gpu-title`, `node-gpu-title-unnamed`, `node-failed`, `read-again`,
`node-read-at`, `node-read-again-done`. `node-gpus-probed` stays for `ServerForm.tsx`; the node page
stops using it.

## 3. Criteria

- **52.1 The reply's fields.** `node.ts` reads per GPU row `memory` as `{totalMib, usedMib}` when
  both are finite numbers of at least 0, else `null`; `memoryReason` as text or `null`; and the
  reply's `memoryReadAt` as text or `null`. A reply without these fields (an older bff) reads as rows
  with no reading.
- **52.2 Which mode, which reads.** The section is live when `gpus` is a list with at least one row
  whose `memory` is not `null`; otherwise it is in probe mode. At arrival the page requests
  `GET /api/node` and, only when that reply is not live, `GET /api/node/devices`; a live arrival
  requests no `/api/node/devices` at all. The page's skeleton (17a.4) stays until the reads it needs
  have answered.
- **52.3 The live section's head.** After `h2` `node-gpu-memory-title` comes one `p` with
  `node-gpu-memory-live`, the `{0}` a `time` element whose `datetime` is `memoryReadAt` as sent and
  whose text is its local time to the minute (the page's `shown`); the line is left out when
  `memoryReadAt` is `null` or does not parse. Neither `node-gpu-memory-probed` nor "As of" shows.
- **52.4 A live row with a reading.** One block per `gpus` row, in the reply's order: the label
  (52.5), the text `node-gpu-memory` with free = max(0, total - used) and the total, and a
  `role="meter"` named by the label (`aria-labelledby`), `aria-valuemin` 0, `aria-valuemax` the total,
  `aria-valuenow` the used clamped to 0..total, its fill the same share. The ROCm1 case: total 32624,
  used 30100 reads "2524 MiB free of 32624 MiB".
- **52.5 A live row's label.** n is the row's place in `gpus` from 1, the same n as its `h3` in the
  GPUs section. With a name and a PCI address: `node-gpu-memory-host` (n, name, pci); with a PCI
  address and no name: `node-gpu-memory-host-unnamed` (n, pci); with no PCI address: `node-gpu-title`
  (n, name), or `node-gpu-title-unnamed` (n) with no name either.
- **52.6 A live row with a reason.** The label (52.5), then one `p.muted` with
  `node-gpu-memory-no-source` for `memory-no-source` and `node-gpu-memory-read-failed` for
  `memory-read-failed` or any other or missing reason; no meter and no `node-gpu-memory` text. The
  block looks like a meter row: label bold, `--space-1` inside, `--space-4` before the next block (24
  A5 R1). Today's CSS selects rows by their meter, so the coder gives every memory row one class; if
  the class declares a size, amend `fe/src/HearthTokens.test.ts` H1a.12 by name.
- **52.7 Probe mode.** The section shows the probe's rows exactly as 23 A5.1 (label, text, meter,
  `node-gpu-memory-none` for an empty probe, `node-failed` with Read again for a failed probe read),
  with `node-gpu-memory-probed` in place of `node-gpus-probed`, the same `time` element of `probedAt`
  and the same condition (left out when `probedAt` is `null` or does not parse). No host row shows.
  When at least one `gpus` row has `memoryReason` `memory-read-failed`, one `p` with
  `node-gpu-memory-live-failed` comes first after the `h2`, before the probe's time line.
- **52.8 Manager down.** A reply with `gpus` `null` and `memoryReadAt` `null` (the stub's
  `node=down`) is probe mode: the GPUs section keeps AN.13's sentence, the memory section reads the
  probe and shows what 52.7 says for its answer.
- **52.9 Read again.** It requests `GET /api/node` and, only when that reply is not live,
  `GET /api/node/devices`. A reply that turns the section live replaces the probe rows with the host
  rows (and the reverse). Everything else stays as 23 A10.1 and 24 A10.1: the page stays on screen, a
  second press sends nothing, `node-read-again-done` in the status line on success, a reread that
  fails keeps the last page, and a reread landing after the page was left touches nothing.
- **52.10 The tab's return.** While the section is live and no read runs, a `visibilitychange` to
  visible requests `GET /api/node` once (no probe read, no Hugging Face re-read). A live answer
  replaces the page's node and its `node-read-at` moment; any other answer (failure, 401, 403, a reply
  with no reading or with `gpus` `null`) changes nothing and signs nothing out. It writes no status
  line, moves no focus and is no live region (`fe/DESIGN.md` 6, Live state). In probe mode a return
  requests nothing.
- **52.11 No timer.** With the tab visible and nobody acting, the page makes no request after its
  arrival reads (fake timers advanced 60 s: no further `/api/node` or `/api/node/devices` call).
- **52.12 The UX states** (`fe/ux/stub.py`, `fe/ux/check.js`), each run by the check at 1280 and
  320 px, light and dark, axe-core and no sideways scroll:
  - stub: `NODE` (`node=ok`) gets `memoryReadAt` `null` and every row `memory` `null` with
    `memoryReason` `memory-no-source` (a Windows-like node: probe mode); `NODE_DOWN` `memoryReadAt`
    `null`;
  - stub `node=live`: `0000:03:00.0` and `0000:07:00.0`, both "AMD Radeon AI PRO R9700", amdgpu,
    32624 MiB with 2210 and 30100 used, and the iGPU `0000:80:00.0` "AMD Radeon Graphics", amdgpu,
    2048 MiB with 391 used; `memoryReadAt` `2026-12-09T09:14:03Z`;
  - stub `node=mixed`: the R9700 `0000:03:00.0` with a reading (32624, 18210), the NVIDIA and Intel
    rows of `GPUS` with `memory-no-source`;
  - stub `node=readfailed`: the three rows of `node=live` each with `memory-read-failed`,
    `memoryReadAt` `null`;
  - stub `node=long`: each of the 32 rows gets a reading (32624, 16000) and `memoryReadAt` is set, so
    32 live labels of 256 unbroken characters must wrap inside their block at 320 px;
  - check `node-gpu-memory` (existing, `node=ok&probe=node`): 3 meters, a `p` holding the text of
    `node-gpu-memory-probed` before `{0}`;
  - check `node-gpu-memory-live` (`node=live`): 3 meters, a `p` holding the text of
    `node-gpu-memory-live` before `{0}`;
  - check `node-gpu-memory-mixed` (`node=mixed`): 1 meter, 2 `p` with `node-gpu-memory-no-source`;
  - check `node-gpu-memory-read-failed` (`node=readfailed&probe=node`): 3 meters (the probe's), a `p`
    with `node-gpu-memory-live-failed`;
  - check `node-long`: also 32 meters.

Existing tests that change with this brief (the tester updates them, citing 52.n): in
`fe/src/NodeMemory24.test.tsx` the 23 A5.1 test that reads "As of" (now 52.7's line) and the 23
A10.1 test "Read again reads both routes again" (both routes only in probe mode, 52.9). Their node
fixtures carry no `memory`, so the rest stay in probe mode and should pass unchanged.

## 4. Keyboard, focus and screen reader

- Nothing new takes focus: the meters, labels and sentences are not focusable, and the Tab order of
  the page is unchanged (Read again, Copy this page, the Hugging Face section's controls).
- Each meter's accessible name is its label, which names the card by number, name and PCI address
  ([4.1.2 Name, Role, Value](https://www.w3.org/TR/WCAG22/#name-role-value)); the figures are also
  text beside it, so neither colour nor the bar alone carries them
  ([1.4.1 Use of Color](https://www.w3.org/TR/WCAG22/#use-of-color),
  [1.3.1 Info and Relationships](https://www.w3.org/TR/WCAG22/#info-and-relationships)).
- The meter keeps 24 A5.2's colours: fill `--accent` against the `--line` track at 3:1 in both themes
  ([1.4.11 Non-text Contrast](https://www.w3.org/TR/WCAG22/#non-text-contrast)); the muted reason
  sentence keeps `--muted`'s 4.5:1 ([1.4.3 Contrast (Minimum)](https://www.w3.org/TR/WCAG22/#contrast-minimum)).
- Read again's outcome is announced by its existing status line
  ([4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages)); the tab-return re-read
  announces nothing, as the Overview's badge poll.
- No auto-updating on a timer ([2.2.2 Pause, Stop, Hide](https://www.w3.org/TR/WCAG22/#pause-stop-hide)).
- At 320 px and 200 % text every label wraps inside its block, no sideways scroll
  ([1.4.10 Reflow](https://www.w3.org/TR/WCAG22/#reflow), [1.4.4 Resize Text](https://www.w3.org/TR/WCAG22/#resize-text)).

## 5. Out of scope

- The placement views' use of the probe (`GpuSplit.tsx`, `ServerForm.tsx`) and `node-gpus-probed`.
- Moving the meters into the GPUs section's blocks (now possible by PCI address; a later slice, see
  section 7 advice 1).
- Tying an engine device id (ROCm1) to a card (`ARCHITECTURE.md` section 3: not designed).
- A note that the iGPU's figure is its carve-out, NVIDIA and Windows live values, a timed poll.
- Copy this page copies whatever the section shows; no change to it.

## 6. Questions only the user can answer

1. Should the live meters refresh on their own while the page is open (every 5 s, as the Overview's
   badge), with a Pause button for WCAG 2.2.2? Taken here: no (Read again and the tab's return only).

## 7. Advice for a next slice (ranked)

1. With host rows keyed by PCI address, fold each card's meter into its block in the GPUs section
   and drop the separate memory section in live mode: one place per card, no repeated label, half the
   page height on this node. The probe fallback then stays as its own section.
2. Show GiB with one decimal beside MiB for cards above 4 GiB ("30.1 of 31.9 GiB used"): five-digit
   MiB figures are hard to compare at a glance (preference).
