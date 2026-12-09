// Brief 52 (fe/briefs/52-live-gpu-memory.md, criteria 52.2 to 52.11): the node
// page's GPU memory section shows each card's live VRAM when GET /api/node
// carries a reading, and the engine's probe otherwise. Criterion 52.1 is the
// reader (NodeReply52.test.ts); 52.12 is the UX check (NodeLive52Ux.test.ts).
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
  NODE,
  deferred,
  en,
  fakeBff,
  navigate,
  quiet,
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
    memory: { totalMib: 32624, usedMib: 2210 },
    memoryReason: null,
  },
  {
    pci: '0000:07:00.0',
    vendor: '1002',
    name: R9700,
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
    memory: { totalMib: 32624, usedMib: 30100 },
    memoryReason: null,
  },
  {
    pci: '0000:80:00.0',
    vendor: '1002',
    name: 'AMD Radeon Graphics',
    driver: 'amdgpu',
    version: '7.1.9.31600000',
    vulkan: { driver: 'radv', info: 'Mesa 25.2.0' },
    memory: { totalMib: 2048, usedMib: 391 },
    memoryReason: null,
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

/** The host with the given GPU rows and the moment of their reading. */
function liveNode(
  gpus: unknown[] = LIVE_GPUS,
  over: Record<string, unknown> = {},
): Record<string, unknown> {
  return { ...NODE, gpus, memoryReadAt: READ_AT, ...over }
}

/** The host of a probe-mode reply: its rows carry no reading, the moment is null. */
function probeNode(
  over: Record<string, unknown> = {},
): Record<string, unknown> {
  return { ...NODE, memoryReadAt: null, ...over }
}

async function open(options: BffOptions = {}) {
  const bff = fakeBff({ node: liveNode(), devices: PROBE, ...options })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 2, name: en('node-gpus') })
  return { bff, main }
}

/** The GPU memory section: what follows its h2 up to the next h2. */
function memorySection(main: HTMLElement): HTMLElement[] {
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('node-gpu-memory-title'),
  })
  const out: HTMLElement[] = []
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    out.push(el as HTMLElement)
  }
  return out
}

function meters(main: HTMLElement): HTMLElement[] {
  return [...main.querySelectorAll<HTMLElement>('[role="meter"]')]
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
  const holder = within(main).getByText(label)
  let el: HTMLElement = holder
  while (el.parentElement && el.parentElement.tagName !== 'MAIN') {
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
    node: liveNode(),
    devices: () => new Promise(() => undefined),
  })
  expect(meters(main), 'the live rows show').toHaveLength(3)
  expect(bff.to('GET', '/api/node/devices'), 'no probe read').toHaveLength(0)
})

test('52.2: a node with no reading (probe mode) reads GET /api/node/devices on arrival too', async () => {
  const { bff } = await open({ node: probeNode() })
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(1)
})

test('52.2: in probe mode the skeleton stays until the probe has answered, not only the node', async () => {
  const gate = deferred()
  const bff = fakeBff({ node: probeNode(), devices: () => gate.promise })
  render(<App />)
  navigate('#/node')
  const main = screen.getByRole('main')
  await within(main).findByText(en('node-loading'))
  await waitFor(() =>
    expect(bff.to('GET', '/api/node/devices')).toHaveLength(1),
  )
  expect(
    within(main).queryByRole('heading', { level: 2, name: en('node-gpus') }),
    'the page is still the skeleton',
  ).toBeNull()
  await act(async () => {
    gate.resolve(reply(200, PROBE))
  })
  await within(main).findByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
})

test('52.2: a node that is live in some rows and not in others is live: no probe row shows beside the host rows', async () => {
  const { main } = await open({
    node: liveNode([
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], memory: null, memoryReason: 'memory-no-source' },
      { ...LIVE_GPUS[2], memory: null, memoryReason: 'memory-read-failed' },
    ]),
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

test('52.3: after the h2 a line `Live reading at {time}`, the time carrying the moment as sent and showing its local time, before the first row; no probe line shows', async () => {
  const { main } = await open({ node: liveNode() })
  const section = memorySection(main)
  const line = section[0]!
  expect(line.textContent, 'the first thing under the heading').toBe(
    `Live reading at ${shown(READ_AT)}`,
  )
  const time = line.querySelector('time')
  expect(time?.getAttribute('datetime'), 'the moment as sent').toBe(READ_AT)
  expect(time?.textContent, 'in local time, to the minute').toBe(shown(READ_AT))
  expect(line.compareDocumentPosition(meters(main)[0]!)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  )
  expect(
    section.some((el) => /Measured by|As of/.test(el.textContent ?? '')),
    'no probe line',
  ).toBe(false)
})

test('52.3: the live line is left out when memoryReadAt is null or does not parse, and the rows still show', async () => {
  for (const at of [null, 'soon']) {
    const { main } = await open({
      node: liveNode(LIVE_GPUS, { memoryReadAt: at }),
    })
    const section = memorySection(main)
    expect(
      section.some((el) =>
        (el.textContent ?? '').startsWith('Live reading at'),
      ),
      `no live line for ${String(at)}`,
    ).toBe(false)
    expect(
      section.some((el) => el.querySelector('time')),
      'no time',
    ).toBe(false)
    expect(meters(main), 'the rows still show').toHaveLength(3)
    cleanup()
    startAt('#/')
  }
})

// ── 52.4: a live row with a reading ─────────────────────────────────────────

test('52.4: one block per GPU row in the reply’s order, the free and total MiB as text, and a meter named by the label with the used MiB', async () => {
  const { main } = await open({ node: liveNode() })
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
    node: liveNode([
      { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 40000 } },
      { ...LIVE_GPUS[2], memory: { totalMib: 0, usedMib: 0 } },
      LIVE_GPUS[0],
    ]),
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
    node: liveNode([
      { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 40000 } },
    ]),
  })
  const [meter] = meters(main)
  expect(meter!.firstElementChild?.getAttribute('style'), 'the fill').toContain(
    'width: 100%',
  )
})

// ── 52.5: a live row's label ────────────────────────────────────────────────

test('52.5: the label numbers the row as the GPUs heading does, with its PCI address when it has one and its name when it has one', async () => {
  const { main } = await open({
    node: liveNode([
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], name: null },
      { ...LIVE_GPUS[2], pci: null },
      { ...LIVE_GPUS[0], name: null, pci: null },
    ]),
  })
  const labels = [
    en('node-gpu-memory-host', '1', R9700, '0000:03:00.0'),
    en('node-gpu-memory-host-unnamed', '2', '0000:07:00.0'),
    en('node-gpu-title', '3', 'AMD Radeon Graphics'),
    en('node-gpu-title-unnamed', '4'),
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
    node: liveNode([
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], memory: null, memoryReason: 'memory-no-source' },
      { ...LIVE_GPUS[2], memory: null, memoryReason: 'memory-read-failed' },
    ]),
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
    node: liveNode([
      LIVE_GPUS[0],
      { ...LIVE_GPUS[1], memory: null, memoryReason: null },
      { ...LIVE_GPUS[2], memory: null, memoryReason: 'memory-whatever' },
    ]),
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
  const { main } = await open({ node: probeNode(), devices: PROBE })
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
      node: probeNode(),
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
    node: probeNode({
      gpus: LIVE_GPUS.map((gpu) => ({
        ...gpu,
        memory: null,
        memoryReason: 'memory-read-failed',
      })),
    }),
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
    node: probeNode({
      gpus: LIVE_GPUS.map((gpu) => ({
        ...gpu,
        memory: null,
        memoryReason: 'memory-no-source',
      })),
    }),
    devices: PROBE,
  })
  expect(
    within(main).queryByText(en('node-gpu-memory-live-failed')),
    'no failure sentence',
  ).toBeNull()
  expect(meters(main), 'the probe rows').toHaveLength(2)
})

// ── 52.8: the manager down ──────────────────────────────────────────────────

test('52.8: a reply with gpus null and no moment is probe mode: the GPUs section keeps its sentence and the memory section shows the probe', async () => {
  const { bff, main } = await open({
    node: probeNode({
      os: null,
      vulkan: null,
      gpus: null,
      nodeInfo: { key: 'client-unavailable', args: [] },
    }),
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
    node: () =>
      ++reads === 1 ? reply(200, probeNode()) : reply(200, liveNode()),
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
    node: () =>
      ++reads === 1 ? reply(200, liveNode()) : reply(200, probeNode()),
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

test('52.9: a live Read again that fails keeps the live page, reads no probe and says nothing done', async () => {
  let reads = 0
  const { bff, main } = await open({
    node: () =>
      ++reads === 1
        ? reply(200, liveNode())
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

// ── 52.10: the tab comes back ───────────────────────────────────────────────

/** Sets document.visibilityState and tells the page the tab changed. */
function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

test('52.10: when the tab becomes visible while the section is live, GET /api/node is read once and its reading replaces the rows; no probe and no Hugging Face read', async () => {
  let reads = 0
  const { bff, main } = await open({
    node: () =>
      ++reads === 1
        ? reply(200, liveNode())
        : reply(
            200,
            liveNode([
              LIVE_GPUS[0],
              { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 31000 } },
              LIVE_GPUS[2],
            ]),
          ),
  })
  await quiet(bff)
  const hf = bff.to('GET', '/api/hf/account').length
  const devices = bff.to('GET', '/api/node/devices').length
  showTab('hidden')
  await flush()
  expect(reads, 'a hidden tab reads nothing').toBe(1)
  showTab('visible')
  await waitFor(() =>
    expect(
      meters(main)[1]!.getAttribute('aria-valuenow'),
      'the new reading',
    ).toBe('31000'),
  )
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(devices)
  expect(bff.to('GET', '/api/hf/account')).toHaveLength(hf)
  expect(
    within(main).getByText(en('node-gpu-memory', '1624', '32624')),
    'the new free figure',
  ).not.toBeNull()
  expect(
    within(main)
      .queryAllByRole('status')
      .some((s) => (s.textContent ?? '') !== ''),
    'no status line is written',
  ).toBe(false)
})

test('52.10: a return whose answer is a failure, a 401, a reply with no reading or gpus null changes nothing and signs nobody out', async () => {
  const answers: unknown[] = [
    reply(500, { key: 'client-other', args: [] }),
    reply(401, { key: 'session-required', args: [] }),
    reply(200, probeNode()),
    reply(
      200,
      probeNode({
        gpus: null,
        nodeInfo: { key: 'client-unavailable', args: [] },
      }),
    ),
  ]
  for (const answer of answers) {
    let reads = 0
    const { bff, main } = await open({
      node: () =>
        ++reads === 1 ? reply(200, liveNode()) : (answer as Response),
    })
    await quiet(bff)
    showTab('visible')
    await waitFor(() => expect(reads).toBe(2))
    await flush()
    expect(
      meters(main).map((m) => m.getAttribute('aria-valuenow')),
      'the rows as they were',
    ).toEqual(['2210', '30100', '391'])
    expect(
      document.querySelector('input[type="password"]'),
      'nobody is signed out',
    ).toBeNull()
    cleanup()
    startAt('#/')
    Reflect.deleteProperty(document, 'visibilityState')
  }
})

test('52.10: in probe mode a return requests nothing', async () => {
  const { bff } = await open({ node: probeNode(), devices: PROBE })
  await quiet(bff)
  const nodes = bff.to('GET', '/api/node').length
  const devices = bff.to('GET', '/api/node/devices').length
  showTab('visible')
  await flush()
  expect(bff.to('GET', '/api/node')).toHaveLength(nodes)
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(devices)
})

/** The Read at line's moment as sent. */
function readAtMoment(main: HTMLElement): string | null {
  const line = [...main.querySelectorAll('p')].find((p) =>
    /^Read at /.test(p.textContent ?? ''),
  )
  return line?.querySelector('time')?.getAttribute('datetime') ?? null
}

test('52.10: a tab return that answers after a Read again which landed newer keeps the Read again figures and its moment', async () => {
  const tab = deferred()
  let reads = 0
  const { bff, main } = await open({
    node: () => {
      reads += 1
      if (reads === 1) return reply(200, liveNode())
      if (reads === 2) return tab.promise
      return reply(
        200,
        liveNode([
          LIVE_GPUS[0],
          { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 5000 } },
          LIVE_GPUS[2],
        ]),
      )
    },
  })
  await quiet(bff)
  showTab('visible')
  await waitFor(() => expect(reads, 'the tab return reads').toBe(2))
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() => expect(reads, 'Read again reads').toBe(3))
  await waitFor(() =>
    expect(meters(main)[1]!.getAttribute('aria-valuenow')).toBe('5000'),
  )
  const moment = readAtMoment(main)
  await act(async () => {
    tab.resolve(
      reply(
        200,
        liveNode([
          LIVE_GPUS[0],
          { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 31000 } },
          LIVE_GPUS[2],
        ]),
      ),
    )
  })
  await flush()
  expect(
    meters(main)[1]!.getAttribute('aria-valuenow'),
    'the older tab answer is dropped',
  ).toBe('5000')
  expect(readAtMoment(main), 'the Read again moment stays').toBe(moment)
})

test('52.10: two quick returns of the tab leave at most the newest answer on screen: the older answer, landing last, is dropped', async () => {
  const first = deferred()
  const second = deferred()
  let reads = 0
  const { bff, main } = await open({
    node: () => {
      reads += 1
      if (reads === 1) return reply(200, liveNode())
      if (reads === 2) return first.promise
      if (reads === 3) return second.promise
      return reply(200, liveNode())
    },
  })
  await quiet(bff)
  showTab('visible')
  await waitFor(() => expect(reads).toBe(2))
  showTab('hidden')
  showTab('visible')
  await waitFor(() => expect(reads, 'the second return reads').toBe(3))
  await act(async () => {
    second.resolve(
      reply(
        200,
        liveNode([
          LIVE_GPUS[0],
          { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 9000 } },
          LIVE_GPUS[2],
        ]),
      ),
    )
  })
  await waitFor(() =>
    expect(meters(main)[1]!.getAttribute('aria-valuenow')).toBe('9000'),
  )
  await act(async () => {
    first.resolve(
      reply(
        200,
        liveNode([
          LIVE_GPUS[0],
          { ...LIVE_GPUS[1], memory: { totalMib: 32624, usedMib: 1000 } },
          LIVE_GPUS[2],
        ]),
      ),
    )
  })
  await flush()
  expect(
    meters(main)[1]!.getAttribute('aria-valuenow'),
    'the older answer is not on screen',
  ).toBe('9000')
})

test('52.10: a tab return while Read again runs sends no request', async () => {
  const gate = deferred()
  let reads = 0
  const { bff, main } = await open({
    node: () => {
      reads += 1
      return reads === 1 ? reply(200, liveNode()) : gate.promise
    },
  })
  await quiet(bff)
  fireEvent.click(
    within(main).getAllByRole('button', { name: 'Read again' })[0]!,
  )
  await waitFor(() => expect(reads).toBe(2))
  showTab('visible')
  await flush()
  expect(reads, 'no request while Read again runs').toBe(2)
  await act(async () => {
    gate.resolve(reply(200, liveNode()))
  })
  await flush()
})

// ── 52.11: no timer ─────────────────────────────────────────────────────────

test('52.11: a live page with the tab visible and nobody acting sends no request after its arrival, however long a minute', async () => {
  const { bff } = await open({ node: liveNode() })
  await quiet(bff)
  const before = bff.calls.length
  vi.useFakeTimers()
  await act(async () => {
    vi.advanceTimersByTime(60_000)
  })
  expect(bff.calls.length, 'no request after 60 s').toBe(before)
  vi.useRealTimers()
})

test('52.11: a probe-mode page with the tab visible and nobody acting sends no request after its arrival, however long a minute', async () => {
  const { bff } = await open({ node: probeNode(), devices: PROBE })
  await quiet(bff)
  const before = bff.calls.length
  vi.useFakeTimers()
  await act(async () => {
    vi.advanceTimersByTime(60_000)
  })
  expect(bff.calls.length, 'no request after 60 s').toBe(before)
  vi.useRealTimers()
})
