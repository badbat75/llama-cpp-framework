// Brief 52 (fe/briefs/52-live-gpu-memory.md, criteria 52.2 to 52.9), amended by
// brief 70 (MT.3, MT.6, MT.7, MT.11, MT.13): the node page's Usage section shows
// each card's live VRAM when GET /api/node/metrics carries a reading, and the
// engine's probe otherwise. The tab-return re-read (52.10), the live line
// (52.3) and "no timer" (52.11) went with brief 70: MT.11 and NodeUsage70.test.tsx
// pin the poll and the Updated line. Criterion 52.1 is the reader
// (NodeReader.test.ts, GM73.1); 52.12 is the UX check (NodeLive52Ux.test.ts).
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  METRICS,
  NODE,
  en,
  fakeBff,
  navigate,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

const R9700 = 'AMD Radeon AI PRO R9700'
const READ_AT = '2026-12-09T09:14:03Z'
const PROBED_AT = '2026-11-20T09:14:03Z'

/** Three cards with a live reading: two identical R9700 by PCI address, and the
 * iGPU, whose total is its carve-out. */
const LIVE_GPUS = [
  {
    pci: '0000:03:00.0',
    vendor: '1002',
    name: R9700,
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
    reading: { totalMib: 32624, usedMib: 2210 },
    reason: null,
  },
  {
    pci: '0000:07:00.0',
    vendor: '1002',
    name: R9700,
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
    reading: { totalMib: 32624, usedMib: 30100 },
    reason: null,
  },
  {
    pci: '0000:80:00.0',
    vendor: '1002',
    name: 'AMD Radeon Graphics',
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
    reading: { totalMib: 2048, usedMib: 391 },
    reason: null,
  },
]

/** The probe's rows, the ids the engine gives them. */
const PROBE = {
  probedAt: PROBED_AT,
  devices: [
    {
      id: 'ROCm0',
      name: R9700,
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 32420,
    },
    {
      id: 'ROCm1',
      name: R9700,
      backend: 'ROCm',
      totalMib: 32624,
      freeMib: 30100,
    },
  ],
}

type Row = Record<string, unknown> & {
  pci: string
  reading?: { totalMib: number; usedMib: number } | null
  reason?: string | null
}

/** The host: the rows without the readings (brief 73 GM73.4: /api/node carries
 * no memory field; a card's reading goes through the metrics reply only). */
function hostOf(rows: Row[]): Record<string, unknown> {
  return {
    ...NODE,
    gpus: rows.map((row) => {
      const gpu = { ...row }
      delete gpu.reading
      delete gpu.reason
      return gpu
    }),
  }
}

/** The metrics sample of the same cards: a row with a memory is a reading, a
 * row without one carries its reason. */
function metricsOf(rows: Row[]): Record<string, unknown> {
  return {
    ...METRICS,
    readAt: READ_AT,
    gpus: rows.map((r) =>
      r.reading
        ? { pci: r.pci, ...r.reading, reason: null }
        : { pci: r.pci, reason: r.reason ?? null },
    ),
  }
}

/** The same cards, none with a reading: probe mode (MT.7). */
const NO_READING: Row[] = LIVE_GPUS.map((gpu) => ({
  ...gpu,
  reading: null,
  reason: 'memory-no-source',
}))

async function open(options: BffOptions & { rows?: Row[] } = {}) {
  const { rows = LIVE_GPUS, ...rest } = options
  const bff = fakeBff({
    node: hostOf(rows),
    metrics: metricsOf(rows),
    devices: PROBE,
    ...rest,
  })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 2, name: en('node-gpus') })
  return { bff, main }
}

/** The GPU part of the Usage section (MT.3): what follows the RAM row, up to
 * the next h2. */
function memorySection(main: HTMLElement): HTMLElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const out: HTMLElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    out.push(el as HTMLElement)
  }
  const ram = out.findIndex(
    (el) => el.querySelector('p')?.textContent === en('node-usage-ram'),
  )
  return out.slice(ram + 1)
}

/** The GPU meters: the CPU and RAM rows (MT.4, MT.5) are not among them. */
function meters(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[role="meter"]')].filter(
    (m) => ![en('node-usage-cpu'), en('node-usage-ram')].includes(nameOf(m)),
  )
}

function nameOf(el: HTMLElement): string {
  const labelled = el.getAttribute('aria-labelledby')
  if (labelled)
    return labelled
      .split(/\s+/)
      .map((id) => document.getElementById(id)?.textContent ?? '')
      .join(' ')
      .replace(/\s+/g, ' ')
      .trim()
  return (el.getAttribute('aria-label') ?? '').trim()
}

/** The block of one row: the closest ancestor of its meter, or of its label
 * when it has no meter, that holds the label. */
function blockOf(main: HTMLElement, label: string): HTMLElement {
  // The Usage section only: the history section (70 MT.17) carries the same
  // GPU labels in its chart headings.
  const usage = within(main).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  }).parentElement as HTMLElement
  const holder = within(usage).getByText(label)
  let el: HTMLElement = holder
  while (el.parentElement && el.parentElement !== usage) {
    el = el.parentElement
    if (el.querySelector('[role="meter"]') || el.querySelector('p.muted')) break
  }
  return el
}

/** The time as the page shows it: local time to the minute. */
function shown(iso: string): string {
  return new Date(iso).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** Lets the page's last effects land after a fetch resolved. */
async function flush() {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
}

// ── 52.2: the mode, and which routes are read ───────────────────────────────

test('52.2: a live node answers the arrival alone: GET /api/node/devices is not sent, and the page does not wait for it', async () => {
  const { bff, main } = await open({
    devices: () => new Promise(() => undefined),
  })
  expect(meters(main), 'the live rows show').toHaveLength(3)
  expect(bff.to('GET', '/api/node/devices'), 'no probe read').toHaveLength(0)
})

test('52.2: a node with no reading (probe mode) reads GET /api/node/devices on arrival too', async () => {
  const { bff } = await open({ rows: NO_READING })
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(1)
})

test('52.2: a node that is live in some rows and not in others is live: no probe row shows beside the host rows', async () => {
  const { main } = await open({
    rows: [
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], reading: null, reason: 'memory-no-source' },
      { ...LIVE_GPUS[2], reading: null, reason: 'memory-read-failed' },
    ],
  })
  expect(meters(main), 'one reading, one meter').toHaveLength(1)
  expect(
    within(main).queryByText(/^ROCm0: /),
    'no probe row beside the host rows',
  ).toBeNull()
  expect(
    within(main).queryByText(/^ROCm1: /),
    'no probe row beside the host rows',
  ).toBeNull()
})

// ── 52.3: the live section's head ───────────────────────────────────────────

// ── 52.4: a live row with a reading ─────────────────────────────────────────
test('52.4: one block per GPU row in the reply’s order, the free and total MiB as text, and a meter named by the label with the used MiB', async () => {
  const { main } = await open({})
  const found = meters(main)
  expect(found, 'one meter per row').toHaveLength(3)
  const want: [string, string, string, string][] = [
    [
      en('node-gpu-memory-host', '1', R9700, '0000:03:00.0'),
      '30414 MiB free of 32624 MiB',
      '2210',
      '32624',
    ],
    [
      en('node-gpu-memory-host', '2', R9700, '0000:07:00.0'),
      '2524 MiB free of 32624 MiB',
      '30100',
      '32624',
    ],
    [
      en('node-gpu-memory-host', '3', 'AMD Radeon Graphics', '0000:80:00.0'),
      '1657 MiB free of 2048 MiB',
      '391',
      '2048',
    ],
  ]
  want.forEach(([label, text, used, total], i) => {
    const meter = found[i]!
    expect(nameOf(meter), `row ${i + 1}: named by its label`).toBe(label)
    expect(meter.getAttribute('aria-valuemin'), `${label}: from 0`).toBe('0')
    expect(meter.getAttribute('aria-valuenow'), `${label}: used`).toBe(used)
    expect(meter.getAttribute('aria-valuemax'), `${label}: total`).toBe(total)
    expect(blockOf(main, label).textContent, `${label}: the text`).toContain(
      text,
    )
  })
  const second = found[1]!.firstElementChild as HTMLElement
  expect(
    parseFloat(second.style.width),
    'the fill is the used share, 30100 of 32624',
  ).toBeCloseTo((30100 / 32624) * 100, 1)
})

test('52.4: free is never below 0 and used is held within the total: used above the total reads 0 free at a full meter; a total of 0 gives an empty fill', async () => {
  const { main } = await open({
    rows: [
      { ...LIVE_GPUS[1], reading: { totalMib: 32624, usedMib: 40000 } },
      { ...LIVE_GPUS[2], reading: { totalMib: 0, usedMib: 0 } },
      LIVE_GPUS[0],
    ],
  })
  const [over, empty] = meters(main)
  const overLabel = en('node-gpu-memory-host', '1', R9700, '0000:07:00.0')
  expect(blockOf(main, overLabel).textContent).toContain(
    en('node-gpu-memory', '0', '32624'),
  )
  expect(over!.getAttribute('aria-valuenow'), 'held at the total').toBe('32624')
  expect(
    empty!.firstElementChild?.getAttribute('style') ?? '',
    'no NaN in the fill',
  ).not.toContain('NaN')
})

test('52.4: used above the total fills the meter to 100% and no further: the fill width is clamped', async () => {
  const { main } = await open({
    rows: [{ ...LIVE_GPUS[1], reading: { totalMib: 32624, usedMib: 40000 } }],
  })
  const [meter] = meters(main)
  expect(meter!.firstElementChild?.getAttribute('style'), 'the fill').toContain(
    'width: 100%',
  )
})

// ── 52.5: a live row's label ────────────────────────────────────────────────

test('52.5 (MT.6): the label numbers the row as the GPUs heading does, with its PCI address (every card of the sample has one) and its name when it has one', async () => {
  const { main } = await open({
    rows: [LIVE_GPUS[0], { ...LIVE_GPUS[1], name: null }],
  })
  const labels = [
    en('node-gpu-memory-host', '1', R9700, '0000:03:00.0'),
    en('node-gpu-memory-host-unnamed', '2', '0000:07:00.0'),
  ]
  expect(meters(main).map(nameOf), 'the labels, in order').toEqual(labels)
  const headings = [...main.querySelectorAll('h3')].filter((h) =>
    /^GPU \d/.test(h.textContent ?? ''),
  )
  labels.forEach((label, i) =>
    expect(
      label.startsWith(headings[i]!.textContent ?? '\u0000'),
      `row ${i + 1} is numbered as its GPU heading`,
    ).toBe(true),
  )
})

// ── 52.6: a live row with a reason ──────────────────────────────────────────

test('52.6: a row with a reason and no reading shows its label, one muted sentence for the reason, and no meter or free text; it has the class of a meter row', async () => {
  const { main } = await open({
    rows: [
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], reading: null, reason: 'memory-no-source' },
      { ...LIVE_GPUS[2], reading: null, reason: 'memory-read-failed' },
    ],
  })
  expect(meters(main), 'only the reading has a meter').toHaveLength(1)
  const noSource = blockOf(
    main,
    en('node-gpu-memory-host', '2', R9700, '0000:07:00.0'),
  )
  expect(noSource.querySelector('[role="meter"]')).toBeNull()
  expect(noSource.textContent).not.toContain('MiB free')
  expect(
    noSource.querySelector('p.muted')?.textContent,
    'the reason sentence, muted',
  ).toBe(en('node-gpu-memory-no-source'))
  const failed = blockOf(
    main,
    en('node-gpu-memory-host', '3', 'AMD Radeon Graphics', '0000:80:00.0'),
  )
  expect(failed.querySelector('p.muted')?.textContent).toBe(
    en('node-gpu-memory-read-failed'),
  )
  const meterBlock = blockOf(
    main,
    en('node-gpu-memory-host', '1', R9700, '0000:03:00.0'),
  )
  expect(noSource.className, 'one class for every memory row').toBe(
    meterBlock.className,
  )
  expect(noSource.className, 'the class is set').not.toBe('')
})

test('52.6: a reason that is missing or not one the page knows reads as a failed read', async () => {
  const { main } = await open({
    rows: [
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], reading: null, reason: null },
      { ...LIVE_GPUS[2], reading: null, reason: 'memory-whatever' },
    ],
  })
  expect(meters(main)).toHaveLength(1)
  for (const [n, name, pci] of [
    ['2', R9700, '0000:07:00.0'],
    ['3', 'AMD Radeon Graphics', '0000:80:00.0'],
  ] as const) {
    const block = blockOf(main, en('node-gpu-memory-host', n, name, pci))
    expect(block.querySelector('p.muted')?.textContent).toBe(
      en('node-gpu-memory-read-failed'),
    )
  }
})

// ── 52.7: probe mode ────────────────────────────────────────────────────────

test('52.7: in probe mode the section says `Measured by the engine’s probe at {time}: not a live reading.` with the probe moment as sent, its rows by probe id, and no host row', async () => {
  const { main } = await open({ rows: NO_READING, devices: PROBE })
  const section = memorySection(main)
  expect(section[0]!.textContent, 'the first line').toBe(
    en('node-gpu-memory-probed', shown(PROBED_AT)),
  )
  expect(section[0]!.querySelector('time')?.getAttribute('datetime')).toBe(
    PROBED_AT,
  )
  expect(meters(main).map(nameOf), 'the probe rows').toEqual([
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
  expect(
    section.map((el) => el.textContent).join('\n'),
    'no host row',
  ).not.toContain('0000:03:00.0')
  expect(within(main).queryByText(/^As of /), 'no As of line').toBeNull()
  expect(
    within(main).queryByText(/^Live reading at /),
    'no live line',
  ).toBeNull()
})

test('52.7: the probe line is left out when probedAt is null or does not parse, the rows still show', async () => {
  for (const probedAt of [null, 'soon']) {
    const { main } = await open({
      rows: NO_READING,
      devices: { ...PROBE, probedAt },
    })
    expect(
      memorySection(main).some((el) =>
        (el.textContent ?? '').startsWith("Measured by the engine's probe"),
      ),
      `no probe line for ${String(probedAt)}`,
    ).toBe(false)
    expect(meters(main), 'the rows still show').toHaveLength(2)
    cleanup()
    startAt('#/')
  }
})

test('52.7: when a row’s reason is memory-read-failed, the sentence that the live read failed comes first under the heading, before the probe line', async () => {
  const { main } = await open({
    rows: LIVE_GPUS.map((gpu) => ({
      ...gpu,
      reading: null,
      reason: 'memory-read-failed',
    })),
    devices: PROBE,
  })
  const section = memorySection(main)
  expect(section[0]!.textContent, 'the failure first').toBe(
    en('node-gpu-memory-live-failed'),
  )
  expect(section[1]!.textContent, 'then the probe line').toBe(
    en('node-gpu-memory-probed', shown(PROBED_AT)),
  )
})

test('52.7: a row whose reason is memory-no-source (no failed read) shows no failure sentence', async () => {
  const { main } = await open({
    rows: LIVE_GPUS.map((gpu) => ({
      ...gpu,
      reading: null,
      reason: 'memory-no-source',
    })),
    devices: PROBE,
  })
  expect(
    within(main).queryByText(en('node-gpu-memory-live-failed')),
    'no failure sentence',
  ).toBeNull()
  expect(meters(main), 'the probe rows').toHaveLength(2)
})

// ── 52.8: the manager down ──────────────────────────────────────────────────

test('52.8 (MT.6, MT.7): a node reply with gpus null and a sample with no reading is probe mode: the GPUs section keeps its sentence and the memory section shows the probe', async () => {
  const { bff, main } = await open({
    node: {
      ...NODE,
      os: null,
      vulkan: null,
      gpus: null,
      nodeInfo: { key: 'client-unavailable', args: [] },
    },
    metrics: metricsOf(NO_READING),
    devices: PROBE,
  })
  expect(
    within(main).getByText(en('node-info-unavailable')),
    'the GPUs notice',
  ).not.toBeNull()
  expect(meters(main), 'the probe rows').toHaveLength(2)
  expect(memorySection(main)[0]!.textContent).toBe(
    en('node-gpu-memory-probed', shown(PROBED_AT)),
  )
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(1)
})

// ── 52.9: Read again ────────────────────────────────────────────────────────

test('52.9: Read again in probe mode that reads a live reply turns the section live: the host rows replace the probe rows', async () => {
  let reads = 0
  const { bff, main } = await open({
    metrics: () =>
      reply(200, metricsOf(++reads === 1 ? NO_READING : LIVE_GPUS)),
    devices: PROBE,
  })
  expect(meters(main).map(nameOf)).toEqual([
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() =>
    expect(meters(main).map(nameOf)).toEqual([
      en('node-gpu-memory-host', '1', R9700, '0000:03:00.0'),
      en('node-gpu-memory-host', '2', R9700, '0000:07:00.0'),
      en('node-gpu-memory-host', '3', 'AMD Radeon Graphics', '0000:80:00.0'),
    ]),
  )
  expect(
    within(main).queryByText(/^ROCm0: /),
    'the probe row is gone',
  ).toBeNull()
  expect(
    bff.to('GET', '/api/node/devices'),
    'the probe is not read again',
  ).toHaveLength(1)
})

test('52.9: Read again in live mode that reads a reply with no reading turns the section to the probe, and reads the probe', async () => {
  let reads = 0
  const { bff, main } = await open({
    metrics: () =>
      reply(200, metricsOf(++reads === 1 ? LIVE_GPUS : NO_READING)),
    devices: PROBE,
  })
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(0)
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() =>
    expect(meters(main).map(nameOf)).toEqual([
      `ROCm0: ${R9700}`,
      `ROCm1: ${R9700}`,
    ]),
  )
  expect(memorySection(main)[0]!.textContent).toBe(
    en('node-gpu-memory-probed', shown(PROBED_AT)),
  )
  expect(
    bff.to('GET', '/api/node/devices'),
    'the probe read once, by the reread',
  ).toHaveLength(1)
})

test('52.9: a live Read again whose node read fails keeps the live page, reads no probe and says nothing done', async () => {
  let reads = 0
  const { bff, main } = await open({
    node: () =>
      ++reads === 1
        ? reply(200, hostOf(LIVE_GPUS))
        : reply(500, { key: 'client-other', args: [] }),
  })
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() => expect(reads).toBe(2))
  await flush()
  expect(meters(main), 'the live rows stay').toHaveLength(3)
  expect(bff.to('GET', '/api/node/devices'), 'no probe read').toHaveLength(0)
  expect(
    within(main)
      .queryAllByRole('status')
      .filter((s) => /^Read again at /.test(s.textContent ?? '')),
  ).toHaveLength(0)
})
