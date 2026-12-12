# Brief 73: the web UI stops reading the manager's GPU memory (M7b)

Criteria are numbered **GM73.n**; test names cite them so (`GM73.3`). No `GM73` id exists in `fe/src`
(grep, 2026-12-12). One slice of the tester's size, web only (`fe/src`, `fe/ux`): nothing the user sees
changes. The design is `ARCHITECTURE.md` "Always running, and the node's metrics", "What changes on the
existing routes and the manager" (~10156) and slice 10 (M7, ~10226); M7a, in progress, takes the three
fields out of `GET /api/node` in the bff and the manager.

---

## 0. What exists (main at e3bd1f53, read 2026-12-12)

- **`GET /api/node`** today still carries each `gpus` row's `memory` and `memoryReason` and the
  document's `memoryReadAt` (brief 52, LM4). After M7a it carries none of the three; its other fields
  stay (`ARCHITECTURE.md` ~10158).
- **`GET /api/node/metrics`** (M5, brief 70 MT.1) is the only live source: the observer's newest sample,
  cards by PCI address. Read by `readMetrics()` in `fe/src/node.ts`, the one reader of the newest sample;
  only `fe/src/NodePage.tsx` calls it.
- **`GET /api/node/devices`** is unchanged by M7 (`ARCHITECTURE.md` ~10160: the probe's `freeMib` is a
  placement fact). It is not one of the three fields.

What each listed file does with the GPU memory today:

| File | What it shows | Its source today | After M7b |
| --- | --- | --- | --- |
| `fe/src/node.ts` | nothing (reader) | `readNode()` parses `memory`, `memoryReason`, `memoryReadAt` into `NodeGpu` and `NodeInfo` (52.1) | stops parsing them; the types lose them (GM73.1) |
| `fe/src/NodePage.tsx` | Usage: CPU, RAM, a row per GPU (MT.3 to MT.10) | already `GET /api/node/metrics`, joined to `/api/node`'s rows by `pci` for the label only (MT.6); MT.2 made it stop reading the three fields | no change (GM73.2) |
| `fe/src/GpuSplit.tsx` | each GPU row's "{0} GiB, {1} GiB free" and "Free memory as of {0}." | `GET /api/node/devices` (`totalMib`, `freeMib`, `probedAt`), read once (GD1.3) | no change (GM73.3) |
| `fe/src/ServerForm.tsx` | the GPUs fieldset's rows "{id}: {name} ({total} MiB)" and "As of {0}" | `GET /api/node/devices` | no change (GM73.3) |
| `fe/src/InstanceProfileModelEntry.tsx` | the GPU distribution card (through `GpuSplit`) | `GET /api/node/devices`; the stand-in rows of a saved device list carry `totalMib`/`freeMib` `null` | no change (GM73.3) |
| `fe/src/test/bff.ts` | fake bff | its `NodeGpu` type and `GPUS` rows already have no memory fields; its `/api/node` answers what a test puts in `node` | no change; the test fixtures that still send the fields change (GM73.4) |
| `fe/ux/stub.py` | UX stub | every `GPUS`, `LIVE_GPUS`, `MIXED_GPUS`, `READFAILED_GPUS`, `LONG_GPUS` row carries `memory`/`memoryReason`, `NODE*` carry `memoryReadAt`, and `metrics_cards()` builds the observer's cards from them | the rows lose them; the cards get their own table (GM73.5) |

So the brief's premise "each must move to the observer or drop the figure" holds for `node.ts` and the
stub only. The three placement views never read the manager's reading: their free figure is the
engine probe's, which M7 keeps. They keep their role, as asked.

## 1. Design choices (and why)

1. **One reader of the newest sample, as today**: `readMetrics()`. No second reader, no shared poll: the
   node page is the only place that shows a live figure, and nothing else needs one in this slice.
2. **The placement views keep the probe's figure.** It is the figure llama.cpp's split uses at load
   ("Auto: llama.cpp shares the places by free memory at load"), it is labelled with its moment, and the
   probe rows are keyed by backend id (`ROCm0`), not PCI address, so the observer's cards cannot be
   joined to them without a bff change. Moving them is advice for later (section 6), not this slice.
3. **No visible change, so no strings change.** Every `node-gpu-memory-*` key is still used by the
   Usage section (brief 70 section 2, "Reused unchanged").

## 2. Strings

None added, none removed. `fe/src/strings/en_US.json` is untouched.

## 3. Criteria

- **GM73.1 The node reader** (`fe/src/node.ts`). `NodeGpu` has exactly `pci`, `vendor`, `name`, `driver`,
  `version`, `vulkan`; `NodeInfo` has no `memoryReadAt`. `gpuIn` and `readNode` read none of the three
  fields. A reply that still sends them (an older bff, or the M7a window) reads to the same `NodeInfo`
  as the same reply without them, compared with `toEqual` (so no extra key). `memoryIn` and `mibIn` stay
  (the metrics reader uses them); `NodeGpuMemory` stays as the reading type of `NodeMetricsCard` and
  `ram`, its doc comment citing brief 70 MT.1 instead of brief 52.
- **GM73.2 The node page is unchanged.** The page's requests, order and rendering are those of brief 70
  (MT.2 to MT.13, MT.14 to MT.27) for every metrics state; the MT.2 test "the page no longer reads the
  memory of /api/node" (`fe/src/NodeUsage70.test.tsx` ~354) stays as it is and passes.
- **GM73.3 No production source names the fields.** A test reads every file under `fe/src` that is not
  a test (`*.test.ts`, `*.test.tsx`, `fe/src/test/`) and `fe/ux/stub.py` and `fe/ux/check.js`, and finds
  neither `memoryReason` nor `memoryReadAt`. `GpuSplit.tsx`, `ServerForm.tsx` and
  `InstanceProfileModelEntry.tsx` are not edited: their probe tests (`DevicesDV2c67`, `ServerDevices27`,
  `InstanceProfileEntryDevices67`, the GD1 tests) pass unchanged.
- **GM73.4 Test fixtures.** `fe/src/NodeReply52.test.ts` is retired (its subject, 52.1, is gone; its one
  lasting point is GM73.1's older-bff case). `fe/src/NodeReader.test.ts` expects rows without the two
  fields. `fe/src/NodeLive52.test.tsx` and `fe/src/NodeUsage70.test.tsx` send their card readings
  through the metrics reply only: no `/api/node` row in them carries `memory` or `memoryReason`, except
  the MT.2 test of GM73.2, which sends them on purpose. Every case those files pin today still passes.
- **GM73.5 The UX stub** (`fe/ux/stub.py`). The GPU rows and the `NODE*` documents lose `memory`,
  `memoryReason` and `memoryReadAt`; `GET /api/node` answers every `node=` state as today minus those
  fields. The observer's cards move to a table keyed by `node=` state (`ok`, `live`, `mixed`,
  `readfailed`, `long`), each card `{"pci", "totalMib", "usedMib", "reason": null}` or
  `{"pci", "reason"}`, with today's figures: `ok` three `memory-no-source`; `live` 32624/2210,
  32624/30100, 2048/391; `mixed` 32624/18210 then two `memory-no-source`; `readfailed` three
  `memory-read-failed`; `long` 32 cards of 32624/16000, at the rows' PCI addresses. `GET /api/node/metrics`
  answers, for every `metrics=` and `node=` pair, the same JSON as before this slice.
- **GM73.6 The stub's own tests** (`fe/src/NodeLive52Ux.test.ts`). The 52.12 cases read the figures
  and reasons from GM73.5's card table instead of the rows, with the same numbers; the cases about
  `memoryReadAt` go (GM73.3 covers its absence).
- **GM73.7 UX check states.** `fe/ux/check.js` keeps `node-gpu-memory`, `node-gpu-memory-live`,
  `node-gpu-memory-mixed`, `node-gpu-memory-read-failed` and `node-long` with the same `set`, `hash` and
  `expect`; only their comments change, to say the readings come from the stub's metrics cards. No
  state is added or removed.

## 4. Keyboard, focus and screen reader

Nothing changes: no element, name, role, live region or focus move is added or removed. The node page's
Usage section keeps brief 70's requirements, among them
[2.2.2 Pause, Stop, Hide](https://www.w3.org/TR/WCAG22/#pause-stop-hide) (the Live updates switch) and
[4.1.3 Status Messages](https://www.w3.org/TR/WCAG22/#status-messages) (the poll announces nothing);
GM73.2 and the unchanged UX check states are the guard.

## 5. Out of scope

- The bff and the manager (M7a); `crates/bff/README.md` (M8, docs).
- `fe/briefs/api-contract.md` line 76 and ~215 to 229 still describe the three fields: the coordinator or
  docs updates them with M7a (the designer edits only `fe/DESIGN.md`).
- Any live figure on the placement views, any new poll, any new state.
- `fe/DESIGN.md`: its node page row already names `GET /api/node/metrics` as the live source; no change.

## 6. Advice for a later slice (ranked, not part of M7b)

1. **The GPU distribution card's free figure is a stale probe moment.** On this node ROCm1 reads nearly
   empty while a model holds it, the very bug brief 52 fixed on the node page. Proposed: the bff gives
   each `/api/node/devices` row its PCI address (the engine's `--list-devices` does not print one; the
   manager would join by the host's own device order or by name, an architect's question); the card then
   shows the observer's used figure beside the probe's, "x GiB free now (as of the probe: y)". Needs the
   architect first.
2. **`NodeGpuMemory` is now a metrics type living under a node name.** Rename it `MemoryReading` when
   `node.ts` is next touched for another reason (preference).
