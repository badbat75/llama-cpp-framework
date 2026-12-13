// Brief 70 (fe/briefs/70-node-metrics.md, part A, criteria MT.1 to MT.13): the
// node page's Usage section. CPU, RAM and the GPUs' memory come from
// GET /api/node/metrics, polled every 5 s while the tab is visible and the
// Live updates switch is on; the engine's probe stands in for the GPUs when no
// card has a reading; the old GPU memory section is gone. Brief 79 (NM.1 to
// NM.7) moved the cards with a reading into their GPUs blocks, turned every
// memory bar's text into used of total, and made a failed live read one
// sentence. MT.1's readers are pinned through the page (the shape of their
// answers is the coder's), the geometry of MT.12 and the stub states of MT.27
// belong to the UX check.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  GPUS,
  METRICS,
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
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

const R9700 = 'AMD Radeon AI PRO R9700'
const IGPU = 'AMD Radeon Graphics'
const PCI = ['0000:03:00.0', '0000:07:00.0', '0000:80:00.0']
const READ_AT = '2026-12-12T09:14:03Z'
const PROBED_AT = '2026-11-20T09:14:03Z'

/** The host whose cards are the three of the metrics fixture, by PCI address. */
const HOST = {
  ...NODE,
  gpus: [
    { ...GPUS[0]!, pci: PCI[0]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[1]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[2]!, name: IGPU },
  ],
}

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

/** A sample: the live fixture with `over` laid on it. */
function sample(over: Record<string, unknown> = {}): Record<string, unknown> {
  return { ...METRICS, ...over }
}

/** Cards of a sample, none of them with a reading. */
const NO_READING = PCI.map((pci) => ({ pci, reason: 'memory-no-source' }))

/** One answer per read, in turn; the last one again after. */
function seq(...answers: Array<Record<string, unknown> | (() => unknown)>) {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    const v = typeof a === 'function' ? a() : a
    return v instanceof Response || v instanceof Promise ? v : reply(200, v)
  }
}

const FAILURES: Array<[string, () => Response | Promise<Response>]> = [
  ['a 500', () => reply(500, { key: 'client-other', args: [] })],
  ['a 502 client-other', () => reply(502, { key: 'client-other', args: [] })],
  [
    'a 503 with another key',
    () => reply(503, { key: 'client-other', args: [] }),
  ],
  ['a 504', () => reply(504, { key: 'client-timeout', args: [] })],
  ['a body that is not json', () => reply(200, 'not json')],
  ['a body that is not an object', () => reply(200, [])],
  ['a network failure', () => Promise.reject(new TypeError('failed to fetch'))],
]
const DOWN = () => reply(503, { key: 'metrics-unavailable', args: [] })

/** The clock the page's timers and Date run on; fetch's streams stay real. */
function exactClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

/** Lets the pending answers settle on the real queue, at the current instant. */
async function settle(times = 1) {
  for (let i = 0; i < times; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

/** Advances the fake clock by `ms` in 500 ms slices, settling each one. */
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}

/** Signs in, then opens #/node on the fake clock. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ node: HOST, devices: PROBE, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate('#/node')
  await settle(10)
  return { bff, main: screen.getByRole('main') }
}

const main = () => screen.getByRole('main')
const reads = (bff: ReturnType<typeof fakeBff>) =>
  bff.to('GET', '/api/node/metrics').length
const historyReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter((c) => c.path.startsWith('/api/node/metrics/history'))

/** The Usage section: what follows its h2 up to the next h2. */
function usage(): HTMLElement[] {
  const h2 = within(main()).queryByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  expect(h2, 'the h2 Usage').not.toBeNull()
  const out: HTMLElement[] = []
  for (let el = h2!.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    out.push(el as HTMLElement)
  }
  return out
}

const rowsOf = (): HTMLElement[] =>
  usage().flatMap((el) =>
    el.matches('div.memory-row')
      ? [el]
      : [...el.querySelectorAll<HTMLElement>('div.memory-row')],
  )
const labelOf = (row: HTMLElement) => row.querySelector('p')?.textContent ?? ''
const rowNamed = (label: string): HTMLElement => {
  const row = rowsOf().find((r) => labelOf(r) === label)
  expect(row, `the row ${label}`).toBeDefined()
  return row!
}
const meterOf = (row: HTMLElement) =>
  row.querySelector<HTMLElement>('[role="meter"]')
const mutedOf = (row: HTMLElement) =>
  row.querySelector('p.muted')?.textContent ?? null
const textOf = (row: HTMLElement) =>
  row.querySelectorAll('p')[1]?.textContent ?? ''
const labels = () => rowsOf().map(labelOf)
const switchEl = () =>
  within(main()).getByRole('switch', {
    name: en('node-usage-live'),
  }) as HTMLInputElement
const updated = (): HTMLElement | undefined =>
  usage().find((el) => (el.textContent ?? '').startsWith('Updated at'))
const time = (iso: string) =>
  new Date(iso).toLocaleTimeString(undefined, { timeStyle: 'medium' })

/** The GPU blocks under the `h2` GPUs (18 AN.10): one per `/api/node` row, an
 * `h3` and the `dl.assets` that follows. 79 NM.1 moved the section right after
 * Usage, so the walk ends at the next heading or section; NM.2 and NM.3 added
 * the Memory row to the block of a card the sample carries. */
function blocks(): { heading: string; list: HTMLDListElement }[] {
  const h2 = within(main()).getByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
  const out: { heading: string; list: HTMLDListElement }[] = []
  let heading = ''
  for (let el = h2.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2' || el.tagName === 'SECTION') break
    if (el.tagName === 'H3') heading = (el.textContent ?? '').trim()
    else if (el.tagName === 'DL' && heading !== '') {
      out.push({ heading, list: el as HTMLDListElement })
      heading = ''
    }
  }
  return out
}

/** The `dd` of a block's Memory row: the one that follows the `dt` "Memory"
 * (79 NM.2, NM.3), or null when the block holds no Memory row (NM.5's probe
 * mode, a row the sample carries no card for). */
function memoryDd(list: HTMLDListElement): HTMLElement | null {
  for (let i = 0; i < list.children.length; i++) {
    const el = list.children[i]!
    if (
      el.tagName === 'DT' &&
      (el.textContent ?? '').trim() === en('node-gpu-memory-label')
    ) {
      const next = list.children[i + 1]
      return next && next.tagName === 'DD' ? (next as HTMLElement) : null
    }
  }
  return null
}

function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

const readAgainButton = () =>
  within(main()).getAllByRole('button', { name: en('read-again') })[0]!

// ── MT.1: the readers, through the page ─────────────────────────────────────

test('MT.1 (79 NM.2 to NM.4): a card without a text pci is left out, a card whose figures are no reading shows its reason in its block, a card with a reading keeps its meter there; the /api/node row with no card in the sample gets no Memory row', async () => {
  await open({
    metrics: sample({
      gpus: [
        { pci: PCI[1], totalMib: 32624, usedMib: 100, reason: null },
        { totalMib: 5, usedMib: 5 },
        { pci: 7, totalMib: 5, usedMib: 5 },
        'a string',
        { pci: PCI[0], totalMib: -1, usedMib: 5, reason: null },
      ],
    }),
  })
  expect(
    labels(),
    'no card row stays in Usage: the two that survive sit in their blocks',
  ).toEqual([en('node-usage-cpu'), en('node-usage-ram')])
  const on = blocks()
  expect(on, 'one block per /api/node row').toHaveLength(3)
  const bad = memoryDd(on[0]!.list)
  expect(
    bad,
    'the negative total is no reading: the reason row of block 1',
  ).not.toBeNull()
  expect(bad!.textContent?.trim()).toBe(en('node-gpu-memory-read-failed'))
  expect(
    bad!.querySelector('[role="meter"]'),
    'a negative total is no meter',
  ).toBeNull()
  const good = memoryDd(on[1]!.list)
  expect(
    good!.textContent?.trim(),
    'the reading of block 2, in the used words',
  ).toBe(en('node-memory-used', '100', '32624'))
  expect(good!.querySelector('[role="meter"]'), 'its meter').not.toBeNull()
  expect(
    memoryDd(on[2]!.list),
    'the /api/node row with no card gets no Memory row',
  ).toBeNull()
})

test('MT.1: a cpu whose busyPermille is no number in 0..1000 is no reading: the failed sentence', async () => {
  for (const cpu of [
    { busyPermille: 1500 },
    { busyPermille: '250' },
    { busyPermille: -1 },
    {},
  ]) {
    await open({ metrics: sample({ cpu, cpuReason: null }) })
    const row = rowNamed(en('node-usage-cpu'))
    expect(meterOf(row), JSON.stringify(cpu)).toBeNull()
    expect(mutedOf(row)).toBe(en('node-usage-cpu-failed'))
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

test('MT.1: a 503 metrics-unavailable is unavailable, any other failure is failed', async () => {
  await open({ metrics: DOWN })
  expect(
    within(main()).queryByText(en('node-usage-unavailable')),
  ).not.toBeNull()
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({ metrics: () => reply(503, { key: 'client-other', args: [] }) })
  expect(within(main()).queryByText(en('node-usage-failed'))).not.toBeNull()
  expect(within(main()).queryByText(en('node-usage-unavailable'))).toBeNull()
})

// ── MT.2: arrival ───────────────────────────────────────────────────────────

test('MT.2: the page sends the node, gateway, metrics and the 24 h history together, before any answers; devices only after the metrics, and only in probe mode', async () => {
  const gate = deferred()
  const bff = fakeBff({
    node: () => gate.promise,
    metrics: () => gate.promise,
    metricsHistory: () => gate.promise,
    gatewayEnabled: () => gate.promise,
    devices: PROBE,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  const nodes = bff.to('GET', '/api/node').length
  const gateways = bff.to('GET', '/api/gateway/enabled').length
  navigate('#/node')
  await settle(10)
  expect(bff.to('GET', '/api/node')).toHaveLength(nodes + 1)
  expect(bff.to('GET', '/api/gateway/enabled')).toHaveLength(gateways + 1)
  expect(reads(bff)).toBe(1)
  expect(historyReads(bff).map((c) => c.path)).toEqual([
    '/api/node/metrics/history?range=24h',
  ])
  expect(
    bff.to('GET', '/api/node/devices'),
    'not before the metrics',
  ).toHaveLength(0)
  await act(async () => {
    gate.resolve(reply(200, sample({ gpus: NO_READING })))
  })
})

test('MT.2: the skeleton holds until the node, the gateway and the metrics answered, and does not wait for the history', async () => {
  const metrics = deferred()
  await open({
    metrics: () => metrics.promise,
    metricsHistory: () => new Promise(() => undefined),
  })
  expect(
    within(main()).queryByText(en('node-loading')),
    'still the skeleton',
  ).not.toBeNull()
  expect(
    within(main()).queryByRole('heading', { level: 2, name: en('node-gpus') }),
  ).toBeNull()
  await act(async () => {
    metrics.resolve(reply(200, sample()))
  })
  await settle(5)
  expect(within(main()).queryByText(en('node-loading'))).toBeNull()
  expect(
    within(main()).queryByRole('heading', { level: 2, name: en('node-gpus') }),
  ).not.toBeNull()
})

test('MT.2: no read of devices for a sample with a reading, or with readAt null; one for a sample with a readAt and no reading, an unavailable and a failed answer', async () => {
  const cases: Array<[string, BffOptions, number]> = [
    ['a reading', {}, 0],
    [
      'no sample yet',
      { metrics: sample({ readAt: null, gpus: [], ram: null, cpu: null }) },
      0,
    ],
    ['no reading', { metrics: sample({ gpus: NO_READING }) }, 1],
    ['unavailable', { metrics: DOWN }, 1],
    [
      'failed',
      { metrics: () => reply(502, { key: 'client-other', args: [] }) },
      1,
    ],
  ]
  for (const [name, options, want] of cases) {
    const { bff } = await open(options)
    expect(bff.to('GET', '/api/node/devices'), name).toHaveLength(want)
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

test('MT.2: the page no longer reads the memory of /api/node: a node row with a reading changes nothing', async () => {
  const { bff } = await open({
    node: {
      ...HOST,
      gpus: HOST.gpus.map((g) => ({
        ...g,
        memory: { totalMib: 9, usedMib: 1 },
      })),
      memoryReadAt: READ_AT,
    },
    metrics: sample({ gpus: NO_READING }),
  })
  expect(
    bff.to('GET', '/api/node/devices'),
    'the probe, not the node rows',
  ).toHaveLength(1)
  expect(labels().filter((l) => l.startsWith('ROCm'))).toHaveLength(2)
})

// ── MT.3: where and in what order ───────────────────────────────────────────

test('MT.3 (79 NM.1): Usage is an h2 after the host list and before the GPUs, the Hugging Face account and the engines; the old GPU memory section is gone', async () => {
  await open()
  const h2 = within(main()).getByRole('heading', {
    level: 2,
    name: en('node-usage-title'),
  })
  const list = main().querySelector('dl.assets')!
  const gpus = within(main()).getByRole('heading', {
    level: 2,
    name: en('node-gpus'),
  })
  const hf = within(main()).getByRole('heading', { name: en('hf-title') })
  const engines = within(main()).getByRole('heading', {
    level: 2,
    name: en('node-engines'),
  })
  expect(
    list.compareDocumentPosition(h2) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  // 79 NM.1: the GPUs section moved up to right after Usage.
  expect(
    h2.compareDocumentPosition(gpus) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(
    gpus.compareDocumentPosition(hf) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(
    h2.compareDocumentPosition(engines) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(
    within(main()).queryByRole('heading', { name: 'GPU memory' }),
    'no section at the page end',
  ).toBeNull()
  expect(within(main()).queryByText(/^Live reading at /)).toBeNull()
})

test('MT.3 (79 NM.4): under the h2: the Updated line and the switch on one row, then the stale region, then CPU and RAM, each a div.memory-row; the cards with a block sit in their blocks, not here', async () => {
  await open()
  const els = usage()
  const row = els[0]!
  expect(row.textContent).toContain(en('node-usage-updated', time(READ_AT)))
  expect(
    row.contains(switchEl()),
    'the Updated line and the switch share a row',
  ).toBe(true)
  const stale = els.findIndex((el) => el.matches('div.stale-state'))
  expect(stale, 'the stale region follows the row').toBe(1)
  expect(labels()).toEqual([en('node-usage-cpu'), en('node-usage-ram')])
  expect(rowsOf(), 'every row is a div.memory-row').toHaveLength(2)
})

// ── MT.4: the CPU row ───────────────────────────────────────────────────────

test('MT.4: 250 per mille reads 25 % busy, in a meter named by the label from 0 to 100 with the same text as its value text', async () => {
  await open()
  const row = rowNamed(en('node-usage-cpu'))
  expect(textOf(row)).toBe('25 % busy')
  const meter = meterOf(row)!
  expect(meter.getAttribute('aria-valuemin')).toBe('0')
  expect(meter.getAttribute('aria-valuemax')).toBe('100')
  expect(meter.getAttribute('aria-valuenow')).toBe('25')
  expect(meter.getAttribute('aria-valuetext')).toBe('25 % busy')
  expect(meter.getAttribute('aria-labelledby')).toBeTruthy()
  expect(
    document.getElementById(meter.getAttribute('aria-labelledby')!)
      ?.textContent,
  ).toBe(en('node-usage-cpu'))
  expect(
    parseFloat((meter.firstElementChild as HTMLElement).style.width),
  ).toBeCloseTo(25, 1)
})

test('MT.4: the percentage is rounded: 0 reads 0, 999 reads 100, 254 reads 25, 255 reads 26', async () => {
  for (const [permille, shown] of [
    [0, '0'],
    [999, '100'],
    [254, '25'],
    [255, '26'],
  ] as const) {
    await open({ metrics: sample({ cpu: { busyPermille: permille } }) })
    const row = rowNamed(en('node-usage-cpu'))
    expect(textOf(row), String(permille)).toBe(en('node-usage-cpu-busy', shown))
    expect(meterOf(row)!.getAttribute('aria-valuenow')).toBe(shown)
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

test('MT.4: no cpu: cpu-no-baseline says the load needs two readings, any other reason says it could not be read; no meter', async () => {
  for (const [reason, key] of [
    ['cpu-no-baseline', 'node-usage-cpu-no-baseline'],
    ['cpu-read-failed', 'node-usage-cpu-failed'],
    [null, 'node-usage-cpu-failed'],
  ] as const) {
    await open({ metrics: sample({ cpu: null, cpuReason: reason }) })
    const row = rowNamed(en('node-usage-cpu'))
    expect(meterOf(row), String(reason)).toBeNull()
    expect(mutedOf(row)).toBe(en(key))
    expect(row.querySelectorAll('p'), 'the label and one reason').toHaveLength(
      2,
    )
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

// ── MT.5: the RAM row ───────────────────────────────────────────────────────

test('MT.5 (79 NM.6): total 65536 used 4096 reads 4096 MiB used of 65536 MiB, the meter from 0 to the total at the used, its value text the same words', async () => {
  await open({ metrics: sample({ ram: { totalMib: 65536, usedMib: 4096 } }) })
  const row = rowNamed(en('node-usage-ram'))
  expect(textOf(row)).toBe(en('node-memory-used', '4096', '65536'))
  const meter = meterOf(row)!
  expect(meter.getAttribute('aria-valuemin')).toBe('0')
  expect(meter.getAttribute('aria-valuemax')).toBe('65536')
  expect(meter.getAttribute('aria-valuenow')).toBe('4096')
  expect(
    meter.getAttribute('aria-valuetext'),
    'the value text is the visible text',
  ).toBe(en('node-memory-used', '4096', '65536'))
  expect(
    document.getElementById(meter.getAttribute('aria-labelledby')!)
      ?.textContent,
  ).toBe(en('node-usage-ram'))
  expect(
    parseFloat((meter.firstElementChild as HTMLElement).style.width),
  ).toBeCloseTo(6.25, 1)
})

test('MT.5 (79 NM.6): used above the total reads the total as used at a full meter', async () => {
  await open({ metrics: sample({ ram: { totalMib: 1000, usedMib: 5000 } }) })
  const row = rowNamed(en('node-usage-ram'))
  expect(textOf(row)).toBe(en('node-memory-used', '1000', '1000'))
  expect(meterOf(row)!.getAttribute('aria-valuenow')).toBe('1000')
})

test('MT.5: ram null shows the muted failed sentence and no meter', async () => {
  await open({ metrics: sample({ ram: null, ramReason: 'ram-read-failed' }) })
  const row = rowNamed(en('node-usage-ram'))
  expect(meterOf(row)).toBeNull()
  expect(mutedOf(row)).toBe(en('node-usage-ram-failed'))
})

// ── MT.6: the GPU rows, live mode ───────────────────────────────────────────

test('MT.6 (79 NM.2, NM.4): a card with a reading sits in the Memory row of the block of the /api/node row with that address, in the used words with its meter; the sample order no longer places rows, the /api/node order does', async () => {
  await open({
    metrics: sample({
      gpus: [
        { pci: PCI[2], totalMib: 2048, usedMib: 391, reason: null },
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
      ],
    }),
  })
  expect(labels(), 'no card row stays in Usage').toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
  ])
  const on = blocks()
  expect(on, 'one block per /api/node row').toHaveLength(3)
  expect(
    on.map((b) => b.heading),
    'the blocks in the /api/node order',
  ).toEqual([
    en('node-gpu-title', '1', R9700),
    en('node-gpu-title', '2', R9700),
    en('node-gpu-title', '3', IGPU),
  ])
  const first = memoryDd(on[0]!.list)
  expect(first!.textContent?.trim()).toBe(
    en('node-memory-used', '2210', '32624'),
  )
  expect(first!.querySelector('[role="meter"]')).not.toBeNull()
  expect(
    (first!.querySelector('[role="meter"]') as HTMLElement).getAttribute(
      'aria-valuenow',
    ),
  ).toBe('2210')
  expect(
    (first!.querySelector('[role="meter"]') as HTMLElement).getAttribute(
      'aria-valuemax',
    ),
  ).toBe('32624')
  const third = memoryDd(on[2]!.list)
  expect(third!.textContent?.trim()).toBe(en('node-memory-used', '391', '2048'))
  expect(
    (third!.querySelector('[role="meter"]') as HTMLElement).getAttribute(
      'aria-valuenow',
    ),
  ).toBe('391')
  expect(
    (third!.querySelector('[role="meter"]') as HTMLElement).getAttribute(
      'aria-valuemax',
    ),
  ).toBe('2048')
  expect(
    memoryDd(on[1]!.list),
    'the /api/node row with no card in the sample gets no Memory row',
  ).toBeNull()
})

test('MT.6 (79 NM.4): a card the node does not list stays a Usage row named by its PCI address; a card that matches a block sits in it, the unnamed /api/node row included; every card stays a Usage row when /api/node has no gpus', async () => {
  const { bff } = await open({
    node: {
      ...HOST,
      gpus: [{ ...HOST.gpus[0]!, name: null }, HOST.gpus[1]!],
    },
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 10, usedMib: 1, reason: null },
        { pci: '0000:ff:00.0', totalMib: 10, usedMib: 1, reason: null },
      ],
    }),
  })
  expect(labels().slice(2)).toEqual([en('node-usage-gpu-pci', '0000:ff:00.0')])
  const on = blocks()
  expect(on, 'the two /api/node rows').toHaveLength(2)
  expect(on[0]!.heading, 'the unnamed row keeps its numbered heading').toBe(
    en('node-gpu-title-unnamed', '1'),
  )
  expect(
    memoryDd(on[0]!.list)?.textContent?.trim(),
    'the matching card sits in the block of the unnamed row',
  ).toBe(en('node-memory-used', '1', '10'))
  expect(
    memoryDd(on[1]!.list),
    'the row with no card in the sample gets no Memory row',
  ).toBeNull()
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(0)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({
    node: {
      ...HOST,
      gpus: null,
      nodeInfo: { key: 'client-unavailable', args: [] },
    },
  })
  expect(labels().slice(2)).toEqual(PCI.map((p) => en('node-usage-gpu-pci', p)))
})

test('MT.6 (79 NM.3, NM.4): a card with a reason holds its Memory row as one muted sentence, memory-no-source its own text, any other or a missing reason the read-failed text, with no meter; a card the node does not list stays a Usage row; no probe row', async () => {
  const { bff } = await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], totalMib: 32624, usedMib: 2210, reason: null },
        { pci: PCI[1], reason: 'memory-no-source' },
        { pci: PCI[2], reason: 'memory-whatever' },
        { pci: '0000:ff:00.0' },
      ],
    }),
  })
  const on = blocks()
  expect(on, 'one block per /api/node row').toHaveLength(3)
  expect(
    on[0]!.list.querySelector('[role="meter"]'),
    'the card with the reading keeps its meter in its block',
  ).not.toBeNull()
  const noSource = memoryDd(on[1]!.list)
  expect(noSource!.textContent?.trim()).toBe(en('node-gpu-memory-no-source'))
  expect(noSource!.querySelector('[role="meter"]')).toBeNull()
  const failed = memoryDd(on[2]!.list)
  expect(failed!.textContent?.trim()).toBe(en('node-gpu-memory-read-failed'))
  expect(failed!.querySelector('[role="meter"]')).toBeNull()
  expect(mutedOf(rowNamed(en('node-usage-gpu-pci', '0000:ff:00.0')))).toBe(
    en('node-gpu-memory-read-failed'),
  )
  expect(labels().some((l) => l.startsWith('ROCm'))).toBe(false)
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(0)
})

// ── MT.7: the GPU part, probe mode ──────────────────────────────────────────

test('MT.7: a sample with no card reading: CPU and RAM live, then the probe line and the probe rows, no host row for a card', async () => {
  await open({ metrics: sample({ gpus: NO_READING }) })
  expect(labels().slice(0, 2)).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
  ])
  expect(labels().slice(2)).toEqual([`ROCm0: ${R9700}`, `ROCm1: ${R9700}`])
  const line = usage().find((el) =>
    (el.textContent ?? '').startsWith("Measured by the engine's probe"),
  )
  expect(line?.querySelector('time')?.getAttribute('datetime')).toBe(PROBED_AT)
  const all = usage()
  expect(
    all.indexOf(line!),
    'the probe line comes after the RAM row and before the first probe row',
  ).toBeLessThan(all.indexOf(rowNamed(`ROCm0: ${R9700}`)))
  expect(
    usage()
      .map((e) => e.textContent)
      .join('\n'),
  ).not.toContain(PCI[0])
})

test('MT.7 (79 NM.7): a card with memory-read-failed puts ONE sentence before the probe rows, the failure and the probe figures together with the probe moment; memory-no-source alone shows the probe line as today', async () => {
  const shown = new Date(PROBED_AT).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
  await open({
    metrics: sample({
      gpus: [
        { pci: PCI[0], reason: 'memory-read-failed' },
        { pci: PCI[1], reason: 'memory-no-source' },
      ],
    }),
  })
  const texts = usage().map((e) => e.textContent ?? '')
  const failed = texts.indexOf(en('node-gpu-memory-probed-read-failed', shown))
  expect(failed, 'the one sentence').toBeGreaterThan(-1)
  expect(failed, 'before the probe rows').toBeLessThan(
    usage().indexOf(rowNamed(`ROCm0: ${R9700}`)),
  )
  expect(
    within(main()).queryByText(en('node-gpu-memory-live-failed')),
    'the failure sentence alone is gone',
  ).toBeNull()
  expect(
    texts.some((t) => t.startsWith('Measured by')),
    'the plain probe line is gone',
  ).toBe(false)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({ metrics: sample({ gpus: NO_READING }) })
  const plain = usage().map((e) => e.textContent ?? '')
  expect(
    plain.some((t) => t.includes(en('node-gpu-memory-live-failed'))),
    'no failure sentence',
  ).toBe(false)
  expect(
    plain.some((t) => t.includes("so these are the engine's probe figures")),
    'no combined sentence',
  ).toBe(false)
  expect(
    plain.some((t) => t.startsWith('Measured by')),
    'the probe line shows as today',
  ).toBe(true)
})

test('MT.7: an empty probe says none; a failed probe read says the page failed and offers Read again', async () => {
  await open({
    metrics: sample({ gpus: NO_READING }),
    devices: { probedAt: null, devices: [] },
  })
  expect(within(main()).queryByText(en('node-gpu-memory-none'))).not.toBeNull()
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({
    metrics: sample({ gpus: NO_READING }),
    devices: () => reply(502, { key: 'client-other', args: [] }),
  })
  const section = usage()
  const failed = section.find((el) => el.textContent === en('node-failed'))
  expect(failed, 'the failure sentence').toBeDefined()
  expect(
    section.some(
      (el) =>
        within(el).queryByRole('button', { name: en('read-again') }) !== null ||
        el.tagName === 'BUTTON',
    ),
    'a Read again after it',
  ).toBe(true)
})

test('MT.7 (79 NM.5): a later poll with a reading turns the GPU part live: the blocks gain their Memory rows and the probe rows go; the reverse reads the probe then if the page holds none, and the blocks lose their Memory rows', async () => {
  const { bff } = await open({
    metrics: seq(sample({ gpus: NO_READING }), sample()),
  })
  expect(labels().slice(2)).toEqual([`ROCm0: ${R9700}`, `ROCm1: ${R9700}`])
  expect(
    blocks().filter((b) => memoryDd(b.list) !== null),
    'no Memory row while the section is probe',
  ).toEqual([])
  await step(5000)
  expect(labels().slice(2), 'the probe rows are gone').toEqual([])
  expect(
    blocks().every((b) => memoryDd(b.list) !== null),
    'every block holds its Memory row',
  ).toBe(true)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  const second = await open({
    metrics: seq(sample(), sample({ gpus: NO_READING })),
  })
  expect(second.bff.to('GET', '/api/node/devices')).toHaveLength(0)
  await step(5000)
  expect(second.bff.to('GET', '/api/node/devices'), 'read now').toHaveLength(1)
  expect(labels().slice(2)).toEqual([`ROCm0: ${R9700}`, `ROCm1: ${R9700}`])
  expect(
    blocks().some((b) => memoryDd(b.list) !== null),
    'the Memory rows are gone again',
  ).toBe(false)
  void bff
})

// ── MT.8: no sample yet ─────────────────────────────────────────────────────

const NOTHING = {
  readAt: null,
  gpus: [],
  ram: null,
  ramReason: null,
  cpu: null,
  cpuReason: null,
}

test('MT.8: a sample with readAt null is one sentence under the h2 and nothing else: no Updated line, no switch, no row', async () => {
  await open({ metrics: NOTHING })
  const els = usage()
  expect(
    els
      .filter((e) => e.tagName !== 'DIV' || !e.matches('.stale-state'))
      .map((e) => e.textContent),
  ).toEqual([en('node-usage-no-sample')])
  expect(within(main()).queryByRole('switch')).toBeNull()
  expect(main().querySelector('[role="meter"]')).toBeNull()
})

test('MT.8: the poll runs, and the next sample with a readAt fills the section and announces nothing', async () => {
  const { bff } = await open({ metrics: seq(NOTHING, sample()) })
  expect(reads(bff)).toBe(1)
  await step(5000)
  expect(reads(bff)).toBe(2)
  expect(labels()).toContain(en('node-usage-cpu'))
  expect(within(main()).queryByText(en('node-usage-no-sample'))).toBeNull()
  expect(
    [...main().querySelectorAll('[role="status"],[role="alert"]')].map(
      (e) => e.textContent,
    ),
  ).toEqual(expect.not.arrayContaining([expect.stringMatching(/\S/)]))
})

// ── MT.9: unavailable ───────────────────────────────────────────────────────

test('MT.9: unavailable at arrival is one sentence, the probe rows after it, no Updated line, no switch, no CPU or RAM row, no history section', async () => {
  await open({ metrics: DOWN })
  const els = usage()
  expect(els[0]!.textContent).toBe(en('node-usage-unavailable'))
  expect(within(main()).queryByRole('switch')).toBeNull()
  expect(updated()).toBeUndefined()
  expect(labels()).toEqual([`ROCm0: ${R9700}`, `ROCm1: ${R9700}`])
  expect(
    within(main()).queryByRole('heading', { name: 'Usage history' }),
  ).toBeNull()
})

test('MT.9: no poll starts; Read again tries again', async () => {
  const { bff } = await open({ metrics: seq(DOWN, sample()) })
  await step(60_000)
  expect(reads(bff), 'no poll').toBe(1)
  fireEvent.click(readAgainButton())
  await settle(10)
  expect(reads(bff)).toBe(2)
  expect(labels()).toContain(en('node-usage-cpu'))
})

test('MT.9: an unavailable answer to a later poll is a failed poll: the figures stay and no unavailable sentence shows', async () => {
  const { bff } = await open({ metrics: seq(sample(), DOWN) })
  await step(5000)
  expect(reads(bff)).toBe(2)
  expect(within(main()).queryByText(en('node-usage-unavailable'))).toBeNull()
  expect(textOf(rowNamed(en('node-usage-cpu')))).toBe('25 % busy')
  await step(5000)
  expect(reads(bff), 'the poll goes on').toBe(3)
})

// ── MT.10: failed ───────────────────────────────────────────────────────────

test.each(FAILURES)(
  'MT.10: %s at arrival is a paragraph, not an alert, then the probe rows; the poll runs and its first good sample fills the section',
  async (_name, fail) => {
    const { bff } = await open({
      metrics: seq(fail as () => Response, sample()),
    })
    expect(usage()[0]!.tagName).toBe('P')
    expect(usage()[0]!.textContent).toBe(en('node-usage-failed'))
    expect(main().querySelector('[role="alert"]')).toBeNull()
    expect(labels()).toEqual([`ROCm0: ${R9700}`, `ROCm1: ${R9700}`])
    await step(5000)
    expect(reads(bff)).toBe(2)
    expect(within(main()).queryByText(en('node-usage-failed'))).toBeNull()
    expect(labels()[0]).toBe(en('node-usage-cpu'))
  },
)

// ── MT.11: the poll ─────────────────────────────────────────────────────────

test('MT.11: 60 s visible and idle send 12 metrics reads and no node, devices or history read', async () => {
  const { bff } = await open()
  const nodes = bff.to('GET', '/api/node').length
  const devices = bff.to('GET', '/api/node/devices').length
  const history = historyReads(bff).length
  const before = reads(bff)
  await step(60_000)
  expect(reads(bff) - before).toBe(12)
  expect(bff.to('GET', '/api/node')).toHaveLength(nodes)
  expect(bff.to('GET', '/api/node/devices')).toHaveLength(devices)
  expect(historyReads(bff)).toHaveLength(history)
})

test('MT.11: a read in flight is never joined by a second, and the next one is 5 s after its answer', async () => {
  const gate = deferred()
  let n = 0
  const { bff } = await open({
    metrics: () => (++n === 2 ? gate.promise : reply(200, sample())),
  })
  await step(5000)
  expect(reads(bff)).toBe(2)
  await step(20_000)
  expect(reads(bff), 'one in flight, no second').toBe(2)
  await act(async () => {
    gate.resolve(reply(200, sample()))
  })
  await settle(3)
  await step(4500)
  expect(reads(bff), 'not before 5 s').toBe(2)
  await step(500)
  expect(reads(bff)).toBe(3)
})

test('MT.11: a hidden tab sends no read; its return sends one at once, then the cadence goes on', async () => {
  const { bff } = await open()
  showTab('hidden')
  const before = reads(bff)
  await step(30_000)
  expect(reads(bff)).toBe(before)
  showTab('visible')
  await settle(3)
  expect(reads(bff), 'one read at once').toBe(before + 1)
  await step(5000)
  expect(reads(bff)).toBe(before + 2)
  expect(
    bff.to('GET', '/api/node'),
    'the tab return no longer re-reads the node',
  ).toHaveLength(bff.to('GET', '/api/node').length)
})

test('MT.11: a good sample replaces the figures and the Updated line carries readAt as sent, in local time with seconds', async () => {
  const next = '2026-12-12T09:14:08Z'
  await open({
    metrics: seq(
      sample(),
      sample({ readAt: next, cpu: { busyPermille: 900 } }),
    ),
  })
  const el = updated()!.querySelector('time')!
  expect(el.getAttribute('datetime')).toBe(READ_AT)
  expect(el.textContent).toBe(time(READ_AT))
  await step(5000)
  expect(textOf(rowNamed(en('node-usage-cpu')))).toBe('90 % busy')
  expect(updated()!.querySelector('time')!.getAttribute('datetime')).toBe(next)
  expect(updated()!.querySelector('time')!.textContent).toBe(time(next))
})

test('MT.11: a readAt that does not parse leaves the time out', async () => {
  await open({ metrics: sample({ readAt: 'soon' }) })
  expect(usage()[0]!.querySelector('time')).toBeNull()
  expect(rowsOf().length, 'the rows still show').toBeGreaterThan(0)
})

test('MT.11: a poll that fails keeps the last figures and writes no status line, no alert, and moves no focus', async () => {
  const { bff } = await open({
    metrics: seq(sample(), ...FAILURES.map(([, f]) => f)),
  })
  const active = document.activeElement
  for (let i = 0; i < FAILURES.length; i++) await step(5000)
  expect(reads(bff)).toBe(1 + FAILURES.length)
  expect(textOf(rowNamed(en('node-usage-cpu')))).toBe('25 % busy')
  expect(main().querySelector('[role="alert"]')).toBeNull()
  expect(
    [...main().querySelectorAll('[role="status"]')]
      .filter((s) => !s.matches('.stale-state'))
      .map((s) => s.textContent),
  ).toEqual(expect.not.arrayContaining([expect.stringMatching(/\S/)]))
  expect(document.activeElement).toBe(active)
})

test('MT.11: the Stale state line shows once 15 s pass with no good answer, once, and the next good answer clears it', async () => {
  const { bff } = await open({
    metrics: seq(
      sample(),
      () => reply(502, { key: 'client-other', args: [] }),
      () => reply(502, { key: 'client-other', args: [] }),
      () => reply(502, { key: 'client-other', args: [] }),
      () => reply(502, { key: 'client-other', args: [] }),
      sample(),
    ),
  })
  const notice = () => main().querySelector('div.stale-state p.notice')
  await step(10_000)
  expect(notice(), 'not before 15 s').toBeNull()
  await step(5500)
  expect(notice(), 'the line shows').not.toBeNull()
  expect(notice()!.textContent).toContain('Could not read the state since')
  expect(notice()!.querySelector('time')).not.toBeNull()
  await step(5000)
  expect(
    main().querySelectorAll('div.stale-state p.notice'),
    'said once',
  ).toHaveLength(1)
  await step(5000)
  expect(reads(bff)).toBeGreaterThanOrEqual(6)
  expect(notice(), 'the next good answer clears it').toBeNull()
})

test.each([
  [401, 'session-required', 'signin-session-ended'],
  [403, 'session-not-administrator', 'session-revoked'],
] as const)(
  'MT.11: a %i answer to a poll signs out',
  async (status, key, notice) => {
    await open({
      metrics: seq(sample(), () => reply(status, { key, args: [] })),
    })
    await step(5000)
    await settle(5)
    expect(within(main()).queryByText(en(notice))).not.toBeNull()
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
  },
)

// ── MT.12: the Live updates switch ──────────────────────────────────────────

test('MT.12: a switch named Live updates, On at every arrival, with the word On beside it', async () => {
  await open()
  const sw = switchEl()
  expect(sw.type).toBe('checkbox')
  expect(sw.checked).toBe(true)
  const holder = sw.parentElement!
  expect(holder.textContent).toContain(en('node-usage-live-on'))
  expect(usage()[0]!.contains(sw)).toBe(true)
})

test('MT.12: Off stops the poll at once, the word says Off, the Updated line keeps its time and nothing is written to the server', async () => {
  const { bff } = await open()
  fireEvent.click(switchEl())
  await settle(3)
  expect(switchEl().checked).toBe(false)
  expect(switchEl().parentElement!.textContent).toContain(
    en('node-usage-live-off'),
  )
  const before = reads(bff)
  const at = updated()!.textContent
  await step(30_000)
  expect(reads(bff), 'no read while Off').toBe(before)
  expect(updated()!.textContent).toBe(at)
  expect(bff.calls.filter((c) => c.method !== 'GET')).toHaveLength(0)
})

test('MT.12: a read in flight when the switch goes Off is let land and its answer shows', async () => {
  const gate = deferred()
  let n = 0
  const { bff } = await open({
    metrics: () => (++n === 2 ? gate.promise : reply(200, sample())),
  })
  await step(5000)
  expect(reads(bff)).toBe(2)
  fireEvent.click(switchEl())
  await act(async () => {
    gate.resolve(reply(200, sample({ cpu: { busyPermille: 700 } })))
  })
  await settle(3)
  expect(textOf(rowNamed(en('node-usage-cpu')))).toBe('70 % busy')
  await step(20_000)
  expect(reads(bff), 'no read after it').toBe(2)
})

test('MT.12: On again reads once at once, then the cadence', async () => {
  const { bff } = await open()
  fireEvent.click(switchEl())
  await step(20_000)
  const before = reads(bff)
  fireEvent.click(switchEl())
  await settle(3)
  expect(reads(bff)).toBe(before + 1)
  await step(5000)
  expect(reads(bff)).toBe(before + 2)
})

test('MT.12: the choice is not remembered across visits', async () => {
  await open()
  fireEvent.click(switchEl())
  expect(switchEl().checked).toBe(false)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open()
  expect(switchEl().checked).toBe(true)
})

// ── MT.13: Read again, Copy, tab order ──────────────────────────────────────

test('MT.13: Read again sends the node, gateway, metrics and history reads together, and says it is done only when the node answered', async () => {
  const gate = deferred()
  let nodeReads = 0
  const { bff } = await open({
    node: () => (++nodeReads === 1 ? reply(200, HOST) : gate.promise),
  })
  const nodes = bff.to('GET', '/api/node').length
  const gateways = bff.to('GET', '/api/gateway/enabled').length
  const m = reads(bff)
  const h = historyReads(bff).length
  fireEvent.click(readAgainButton())
  await settle(3)
  expect(bff.to('GET', '/api/node')).toHaveLength(nodes + 1)
  expect(bff.to('GET', '/api/gateway/enabled')).toHaveLength(gateways + 1)
  expect(reads(bff)).toBe(m + 1)
  expect(historyReads(bff)).toHaveLength(h + 1)
  expect(historyReads(bff).at(-1)!.path).toBe(
    '/api/node/metrics/history?range=24h',
  )
  await act(async () => {
    gate.resolve(reply(500, { key: 'client-other', args: [] }))
  })
  await settle(5)
  expect(
    within(main()).queryByText(/^Read again at /),
    'a failed node read says nothing done',
  ).toBeNull()
})

test('MT.13: while Read again runs the poll sends nothing; the next read is 5 s after its metrics answer', async () => {
  const gate = deferred()
  let nodeReads = 0
  const { bff } = await open({
    node: () => (++nodeReads === 1 ? reply(200, HOST) : gate.promise),
  })
  fireEvent.click(readAgainButton())
  await settle(3)
  const m = reads(bff)
  await step(20_000)
  expect(reads(bff), 'no poll while Read again runs').toBe(m)
  await act(async () => {
    gate.resolve(reply(200, HOST))
  })
  await settle(5)
  const after = reads(bff)
  await step(4500)
  expect(reads(bff)).toBe(after)
  await step(500)
  expect(reads(bff)).toBe(after + 1)
})

test('MT.13 (79 NM.6, NM.11): Copy this page writes the Usage label and text lines in the used words, not the switch, the meters or anything of the Live updates row; the cards are copied in their blocks, pinned in NodeGpuMemory79', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  await open()
  fireEvent.click(within(main()).getByRole('button', { name: en('page-copy') }))
  await settle(3)
  expect(writeText).toHaveBeenCalledTimes(1)
  const lines = writeText.mock.calls[0]![0].split('\n')
  const at = lines.indexOf(en('node-usage-title'))
  expect(at, 'the heading').toBeGreaterThan(-1)
  // 79 NM.4 moved the card rows into the blocks: the Usage part ends at RAM.
  expect(lines.slice(at, at + 6)).toEqual([
    en('node-usage-title'),
    en('node-usage-updated', time(READ_AT)),
    en('node-usage-cpu'),
    '25 % busy',
    en('node-usage-ram'),
    en('node-memory-used', '21000', '65536'),
  ])
  expect(lines).not.toContain(en('node-usage-live'))
  expect(lines).not.toContain(en('node-usage-live-on'))
})

test('MT.13: the tab order goes Read again, Copy this page, Live updates, then the Hugging Face controls', async () => {
  await open()
  const tabbable = [
    ...main().querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), summary, [tabindex="0"]',
    ),
  ]
  const at = (el: Element) => tabbable.indexOf(el as HTMLElement)
  const copy = within(main()).getByRole('button', { name: en('page-copy') })
  expect(at(readAgainButton())).toBeLessThan(at(copy))
  expect(at(copy)).toBeLessThan(at(switchEl()))
  const hf = within(main()).getByRole('heading', { name: en('hf-title') })
  const after = tabbable.filter(
    (el) => hf.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
  )
  if (after.length > 0) expect(at(switchEl())).toBeLessThan(at(after[0]!))
})

// ── 70 M6Ac review ──────────────────────────────────────────────────────────

const devicesReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.to('GET', '/api/node/devices').length
const cpuText = () => textOf(rowNamed(en('node-usage-cpu')))

test('70 M6Ac review D1a: a probe that hangs is read once, not once per poll tick, and its late answer shows', async () => {
  const gate = deferred()
  const { bff } = await open({
    metrics: sample({ gpus: NO_READING }),
    devices: () => gate.promise,
  })
  expect(devicesReads(bff), 'the arrival sends one').toBe(1)
  await step(20_000)
  expect(reads(bff), 'the poll ran').toBeGreaterThanOrEqual(4)
  expect(devicesReads(bff), 'no probe per tick').toBe(1)
  await act(async () => {
    gate.resolve(reply(200, PROBE))
  })
  await settle(3)
  expect(labels().slice(2), 'the hung probe answered').toEqual([
    `ROCm0: ${R9700}`,
    `ROCm1: ${R9700}`,
  ])
})

test('70 M6Ac review D1b: a failed probe is not re-sent by the poll; Read again and a live-then-probe turn send it', async () => {
  const { bff } = await open({
    metrics: sample({ gpus: NO_READING }),
    devices: () => reply(502, { key: 'client-other', args: [] }),
  })
  expect(devicesReads(bff)).toBe(1)
  await step(20_000)
  expect(reads(bff), 'the poll ran').toBeGreaterThanOrEqual(4)
  expect(devicesReads(bff), 'no probe per tick').toBe(1)
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(devicesReads(bff), 'Read again tries again').toBe(2)

  cleanup()
  vi.useRealTimers()
  startAt('#/')
  const second = await open({
    metrics: seq(
      sample({ gpus: NO_READING }),
      sample(),
      sample({ gpus: NO_READING }),
    ),
    devices: () => reply(502, { key: 'client-other', args: [] }),
  })
  expect(devicesReads(second.bff)).toBe(1)
  await step(5000)
  expect(devicesReads(second.bff), 'live: no probe').toBe(1)
  await step(5000)
  expect(devicesReads(second.bff), 'back to probe mode: read once').toBe(2)
  await step(10_000)
  expect(devicesReads(second.bff), 'and not again per tick').toBe(2)
})

test('70 M6Ac review D2: a poll read held when Read again is pressed does not overwrite its newer sample', async () => {
  const gate = deferred()
  let n = 0
  const { bff } = await open({
    metrics: () => {
      n += 1
      if (n === 2) return gate.promise
      return reply(200, sample({ cpu: { busyPermille: n === 3 ? 700 : 250 } }))
    },
  })
  await step(5000)
  expect(reads(bff), 'the poll is in flight').toBe(2)
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(reads(bff)).toBe(3)
  expect(cpuText(), 'Read again showed').toBe(en('node-usage-cpu-busy', '70'))
  await act(async () => {
    gate.resolve(reply(200, sample({ cpu: { busyPermille: 100 } })))
  })
  await settle(5)
  expect(cpuText(), 'the older answer is dropped').toBe(
    en('node-usage-cpu-busy', '70'),
  )
})

test('70 M6Ac review D2: no second poll starts while Read again runs, though the held poll read lands first', async () => {
  const pollGate = deferred()
  const nodeGate = deferred()
  let m = 0
  let nodes = 0
  const { bff } = await open({
    metrics: () => (++m === 2 ? pollGate.promise : reply(200, sample())),
    node: () => (++nodes === 1 ? reply(200, HOST) : nodeGate.promise),
  })
  await step(5000)
  expect(reads(bff), 'the poll is in flight').toBe(2)
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(reads(bff), 'Read again sent its metrics read').toBe(3)
  await act(async () => {
    pollGate.resolve(reply(200, sample()))
  })
  await settle(5)
  await step(20_000)
  expect(reads(bff), 'no poll while Read again runs').toBe(3)
  await act(async () => {
    nodeGate.resolve(reply(200, HOST))
  })
  await settle(5)
})

test('70 M6Ac review MT.13: the next poll read is 5 s after Read again metrics answer, though the gateway answers later', async () => {
  const gate = deferred()
  let g = 0
  const { bff } = await open({
    gatewayEnabled: () =>
      ++g === 1
        ? reply(200, { installed: true, enabled: false, active: 'inactive' })
        : gate.promise,
  })
  fireEvent.click(readAgainButton())
  await settle(5)
  const after = reads(bff)
  await step(3000)
  await act(async () => {
    gate.resolve(
      reply(200, { installed: true, enabled: false, active: 'inactive' }),
    )
  })
  await settle(5)
  await step(1500)
  expect(reads(bff), 'not before 5 s from the metrics answer').toBe(after)
  await step(500)
  expect(reads(bff), '5 s after the metrics answer').toBe(after + 1)
})

// ── 70 M6Ad review ──────────────────────────────────────────────────────────

/** After the first read that follows a stall, one more every 5 s. */
async function expectPollResumed(
  bff: ReturnType<typeof fakeBff>,
  before: number,
) {
  await step(10_000)
  const resumed = reads(bff)
  expect(resumed, 'the poll resumed').toBeGreaterThan(before)
  await step(5000)
  expect(reads(bff), 'one read 5 s later').toBe(resumed + 1)
  await step(5000)
  expect(reads(bff), 'and one 5 s after that').toBe(resumed + 2)
}

test('70 M6Ad review D1: a tick that lands while Read again waits for the gateway is skipped, and the poll resumes when the gateway answers', async () => {
  const gate = deferred()
  let g = 0
  const { bff } = await open({
    gatewayEnabled: () =>
      ++g === 1
        ? reply(200, { installed: true, enabled: false, active: 'inactive' })
        : gate.promise,
  })
  fireEvent.click(readAgainButton())
  await settle(5)
  const after = reads(bff)
  await step(6000)
  expect(reads(bff), 'the tick sent nothing, a read is in flight').toBe(after)
  await act(async () => {
    gate.resolve(
      reply(200, { installed: true, enabled: false, active: 'inactive' }),
    )
  })
  await settle(5)
  await expectPollResumed(bff, after)
})

test('70 M6Ad review D2: a tick skipped for a poll read that Read again made stale, whose answer is dropped, does not stop the poll', async () => {
  const gate = deferred()
  let n = 0
  const { bff } = await open({
    metrics: () => (++n === 2 ? gate.promise : reply(200, sample())),
  })
  await step(5000)
  expect(reads(bff), 'the poll read is in flight').toBe(2)
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(reads(bff), 'Read again sent its metrics read').toBe(3)
  await step(6000)
  expect(reads(bff), 'the tick sent nothing, the poll read still runs').toBe(3)
  await act(async () => {
    gate.resolve(reply(200, sample({ cpu: { busyPermille: 100 } })))
  })
  await settle(5)
  await expectPollResumed(bff, 3)
})

// ── 70 M6Ae review ──────────────────────────────────────────────────────────
// The key node-usage-probe-loading is read through en(): it is in the harness
// mirror (fe/src/test/bff.ts EN) and the coder adds it to en_US.json.

const sectionText = () =>
  usage()
    .map((e) => e.textContent ?? '')
    .join('\n')
const probeStatus = () =>
  usage().flatMap((el) =>
    [el, ...el.querySelectorAll<HTMLElement>('[role="status"]')].filter(
      (e) =>
        e.getAttribute('role') === 'status' &&
        e.textContent === en('node-usage-probe-loading'),
    ),
  )
const skeletonLines = () =>
  usage().flatMap((el) => [
    ...(el.matches('.skeleton') ? [el] : []),
    ...el.querySelectorAll('.skeleton'),
  ])
const usageReadAgain = () =>
  usage().filter(
    (el) =>
      el.tagName === 'BUTTON' ||
      within(el).queryByRole('button', { name: en('read-again') }) !== null,
  )

test.each([
  ['live metrics without a reading', { gpus: NO_READING }],
  ['unavailable metrics', 'down'],
] as const)(
  '70 M6Ae review D1: %s, probe read open: a status line, the skeleton past 300 ms, no failure and no Read again; the answer replaces both (D1)',
  async (_name, which) => {
    const gate = deferred()
    await open({
      metrics: which === 'down' ? DOWN : sample(which),
      devices: () => gate.promise,
    })
    expect(probeStatus(), 'the probe-loading status line').toHaveLength(1)
    expect(sectionText()).not.toContain(en('node-failed'))
    expect(usageReadAgain(), 'no Read again in the section').toHaveLength(0)
    expect(skeletonLines(), 'no skeleton before 300 ms').toHaveLength(0)
    await step(500)
    expect(skeletonLines(), 'the skeleton of three lines').toHaveLength(3)
    expect(sectionText()).not.toContain(en('node-failed'))
    expect(usageReadAgain()).toHaveLength(0)
    await act(async () => {
      gate.resolve(reply(200, PROBE))
    })
    await settle(3)
    expect(probeStatus()).toHaveLength(0)
    expect(skeletonLines()).toHaveLength(0)
    expect(labels().filter((l) => l.startsWith('ROCm'))).toEqual([
      `ROCm0: ${R9700}`,
      `ROCm1: ${R9700}`,
    ])
  },
)

test('70 M6Ae review D1: a probe read that fails shows the failure and Read again, and no loading line (D1)', async () => {
  await open({
    metrics: sample({ gpus: NO_READING }),
    devices: () => reply(502, { key: 'client-other', args: [] }),
  })
  expect(sectionText()).toContain(en('node-failed'))
  expect(usageReadAgain().length).toBeGreaterThan(0)
  expect(probeStatus()).toHaveLength(0)
  expect(skeletonLines()).toHaveLength(0)
})

test('70 M6Ae review D2: in the unavailable view a tab hide and return starts no poll in 15 s; Read again still reads once (D2)', async () => {
  const { bff } = await open({ metrics: DOWN })
  expect(reads(bff)).toBe(1)
  showTab('hidden')
  showTab('visible')
  await settle(3)
  await step(15_000)
  expect(reads(bff), 'no metrics read, no poll').toBe(1)
  fireEvent.click(readAgainButton())
  await settle(10)
  expect(reads(bff), 'Read again reads once').toBe(2)
})

const GATEWAY = { installed: true, enabled: false, active: 'inactive' }

test('70 M6Ae review D3: a tab hide and return while Read again waits for the gateway: the poll goes on once it answers (D3)', async () => {
  const gate = deferred()
  let g = 0
  const { bff } = await open({
    gatewayEnabled: () => (++g === 1 ? reply(200, GATEWAY) : gate.promise),
  })
  fireEvent.click(readAgainButton())
  await settle(5)
  const after = reads(bff)
  showTab('hidden')
  showTab('visible')
  await settle(3)
  await act(async () => {
    gate.resolve(reply(200, GATEWAY))
  })
  await settle(5)
  await step(10_000)
  expect(reads(bff), 'a poll read went out').toBeGreaterThan(after)
})

test('70 M6Ae review D3: Live turned off and on while Read again waits for the gateway: the poll goes on once it answers (D3)', async () => {
  const gate = deferred()
  let g = 0
  const { bff } = await open({
    gatewayEnabled: () => (++g === 1 ? reply(200, GATEWAY) : gate.promise),
  })
  fireEvent.click(readAgainButton())
  await settle(5)
  const after = reads(bff)
  fireEvent.click(switchEl())
  fireEvent.click(switchEl())
  await settle(3)
  expect(switchEl().checked).toBe(true)
  await act(async () => {
    gate.resolve(reply(200, GATEWAY))
  })
  await settle(5)
  await step(10_000)
  expect(reads(bff), 'a poll read went out').toBeGreaterThan(after)
})

test('70 M6Ae review D4: a readAt that does not parse leaves out the Updated line and the raw text (D4)', async () => {
  await open({ metrics: sample({ readAt: 'soon' }) })
  expect(rowsOf().length, 'the rows still show').toBeGreaterThan(0)
  expect(updated(), 'no Updated line').toBeUndefined()
  expect(sectionText()).not.toContain('soon')
  expect(sectionText()).not.toContain('Updated at')
})
