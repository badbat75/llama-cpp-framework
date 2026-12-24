// fe/briefs/130-node-live-charts.md, slice B (NC130.14 to .28): the node
// page's live tiles. "NC130.n" is the brief's criterion n. jsdom draws no
// boxes and applies no sheet: the grid, the covered tile, its ring and its
// colours are pinned as the sheet's text, their geometry is the UX check's.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { declOf, rulesOf } from './test/css.ts'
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
import {
  historyBff,
  labelOf,
  mutedOf,
  textOf,
  tilesUnder,
  type HistoryAnswer,
} from './test/metrics.ts'
import strings from './strings/en_US.json'

const R9700 = 'AMD Radeon AI PRO R9700'
const PCI = ['0000:03:00.0', '0000:07:00.0']
const LOOSE = '0000:ff:00.0'
const HOST = {
  ...NODE,
  gpus: [
    { ...GPUS[0]!, pci: PCI[0]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[1]!, name: null },
  ],
}
const CARD1 = en('node-gpu-title', '1', R9700)
const CARD2 = en('node-gpu-title-unnamed', '2')
const CPU = en('node-usage-cpu')
const RAM = en('node-usage-ram')
const USE = en('node-gpu-use-label')
const MEMORY = en('node-gpu-memory-label')

type Fields = Record<string, unknown>
const card = (pci: string, over: Fields = {}): Fields => ({
  pci,
  totalMib: 32624,
  usedMib: 2210,
  reason: null,
  busyPermille: 420,
  busyReason: null,
  tempC: 61,
  tempReason: null,
  vramTempC: 70,
  vramTempReason: null,
  ...over,
})
const sample = (over: Fields = {}): Fields => ({
  ...METRICS,
  gpus: PCI.map((pci) => card(pci)),
  cpuTempC: 58,
  cpuTempReason: null,
  ramTempC: null,
  ramTempReason: 'temperature-no-source',
  ...over,
})
const oneCard = (over: Fields) => sample({ gpus: [card(PCI[0]!, over)] })

/** A series of 60 buckets of 5 s, each the given average or a gap. */
const series = (name: string, avg: (i: number) => number | null) => ({
  name,
  points: Array.from({ length: 60 }, (_, i) => {
    const v = avg(i)
    return v === null ? null : { t: 1000 + i * 5, min: v, avg: v, max: v }
  }),
})
const history = (...list: ReturnType<typeof series>[]) =>
  reply(200, { range: '5m', step: 5, series: list })
const ALL = (cpu = 500) =>
  history(
    series('cpu', () => cpu),
    series('ram', () => 16384),
    series(`gpu:${PCI[0]}`, () => 250),
    series(`vram:${PCI[0]}`, () => 16312),
  )
const good: HistoryAnswer = () => ALL()

const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })
const FAIL = refusal(502, 'client-other')
const DOWN = refusal(503, 'metrics-unavailable')

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})
beforeEach(() => startAt('#/'))

async function settle(times = 10) {
  for (let i = 0; i < times; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}
async function tick(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await settle(3)
}

/** Signs in, then opens #/node on the fake clock. */
async function open(
  options: BffOptions = {},
  answer: HistoryAnswer = good,
  node: unknown = HOST,
) {
  const ctx = historyBff(answer, {
    node: node as Fields,
    devices: { probedAt: null, devices: [] },
    metrics: sample(),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(ctx.bff as ReturnType<typeof fakeBff>)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  navigate('#/node')
  await settle()
  return ctx
}
type Ctx = Awaited<ReturnType<typeof open>>

const main = () => screen.getByRole('main')
const metricsReads = (c: Ctx) => c.bff.to('GET', '/api/node/metrics').length
const counts = (c: Ctx) => [metricsReads(c), c.history.reads.length]
const tiles = () => [...main().querySelectorAll<HTMLElement>('div.metric')]
const tile = (under: string, label: string): HTMLElement => {
  const found = tilesUnder(main(), under).find((t) => labelOf(t) === label)
  expect(found, `the tile ${label} under ${under}`).toBeDefined()
  return found!
}
const system = () => en('node-usage-title')
const cpuTile = () => tile(system(), CPU)
const link = (t: Element) => t.querySelector<HTMLAnchorElement>('a')!
const drawing = (t: Element) =>
  [...t.children].find((c) => c.tagName !== 'P') as Element
const paths = (t: Element) => [...drawing(t).querySelectorAll('path')]
const avgPaths = (t: Element) => [
  ...drawing(t).querySelectorAll('path.node-history-avg'),
]
/** The x and y coordinates of a step path (MT.19). */
function coords(path: Element) {
  const x: number[] = []
  const y: number[] = []
  for (const [, cmd, a, b] of path
    .getAttribute('d')!
    .matchAll(/([MHV])\s*([-\d.]+)(?:[\s,]+([-\d.]+))?/g)) {
    if (cmd === 'M') {
      x.push(Number(a))
      y.push(Number(b))
    } else if (cmd === 'H') x.push(Number(a))
    else y.push(Number(a))
  }
  return { x, y }
}
const paragraph = (words: string) =>
  [...main().querySelectorAll('p')].find((p) => p.textContent === words)
const note = () => paragraph(en('node-charts-note'))
const chartsFailed = () => paragraph(en('node-charts-failed'))
const liveSwitch = () =>
  within(main()).getByRole('switch', { name: en('node-usage-live') })
function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

// ── NC130.21, .25, .26: the reads and their failures ────────────────────

test('NC130.21: at arrival the metrics and the 5 minutes history go out together, before either answers, and no other history read', async () => {
  const gate = deferred()
  const ctx = await open({ metrics: () => gate.promise }, () => gate.promise)
  expect(metricsReads(ctx)).toBe(1)
  expect(
    ctx.bff.calls
      .map((c) => c.path)
      .filter((p) => p.startsWith('/api/node/metrics/history')),
  ).toEqual(['/api/node/metrics/history?range=5m&poll=1'])
})

test('NC130.21: every 5 s after the answers, both in one tick', async () => {
  const ctx = await open()
  const [m, h] = counts(ctx)
  await tick(4999)
  expect(counts(ctx)).toEqual([m, h])
  await tick(1)
  expect(counts(ctx)).toEqual([m! + 1, h! + 1])
})

test.each(['metrics', 'history'])(
  'NC130.21: with the %s answer held, neither is read again; 5 s after it lands, both',
  async (held) => {
    const gate = deferred()
    let n = 0
    let h = 0
    const ctx = await open(
      {
        metrics: () =>
          held === 'metrics' && ++n === 2 ? gate.promise : reply(200, sample()),
      },
      (read) => (held === 'history' && ++h === 2 ? gate.promise : good(read)),
    )
    await tick(5000)
    const sent = counts(ctx)
    await tick(20_000)
    expect(counts(ctx), 'one pair in flight').toEqual(sent)
    await act(async () => {
      gate.resolve(held === 'metrics' ? reply(200, sample()) : ALL())
    })
    await settle()
    await tick(4999)
    expect(counts(ctx)).toEqual(sent)
    await tick(1)
    expect(counts(ctx)).toEqual([sent[0]! + 1, sent[1]! + 1])
  },
)

test('NC130.21: nothing while hidden; both at once on the return', async () => {
  const ctx = await open()
  const [m, h] = counts(ctx)
  showTab('hidden')
  await tick(60_000)
  expect(counts(ctx)).toEqual([m, h])
  showTab('visible')
  await settle()
  expect(counts(ctx)).toEqual([m! + 1, h! + 1])
})

test('NC130.21: nothing with the switch Off; both at once on On', async () => {
  const ctx = await open()
  const [m, h] = counts(ctx)
  fireEvent.click(liveSwitch())
  await tick(60_000)
  expect(counts(ctx)).toEqual([m, h])
  fireEvent.click(liveSwitch())
  await settle()
  expect(counts(ctx)).toEqual([m! + 1, h! + 1])
})

test('NC130.21: Read again sends both', async () => {
  const ctx = await open()
  const [m, h] = counts(ctx)
  fireEvent.click(
    within(main()).getByRole('button', { name: en('read-again') }),
  )
  await settle()
  expect(counts(ctx)).toEqual([m! + 1, h! + 1])
})

test('NC130.21: the page does not wait for the charts: the tiles and their figures show with the history unanswered', async () => {
  await open({}, () => new Promise(() => undefined))
  expect(textOf(cpuTile())).toMatch(/^25 % busy/)
  expect(avgPaths(cpuTile())).toHaveLength(0)
  expect(drawing(cpuTile()).getAttribute('aria-hidden')).toBe('true')
})

test.each([
  [401, 'session-required', 'signin-session-ended'],
  [403, 'session-not-administrator', 'session-revoked'],
])(
  'NC130.21: a %i to the history poll alone shows the sign-in page',
  async (status, key, notice) => {
    const ctx = await open()
    ctx.history.answer = refusal(status, key)
    await tick(5000)
    await settle()
    expect(within(main()).queryByText(en(notice))).not.toBeNull()
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
  },
)

test.each([
  ['a 502', FAIL],
  ['a 503', DOWN],
  ['a network failure', () => Promise.reject(new TypeError('down'))],
  ['a body that is not json', () => reply(200, 'not json')],
])(
  'NC130.25: %s to the history at arrival: the figures show, the tiles keep their empty frames, node-charts-failed stands for the note, no role',
  async (_name, fail) => {
    await open({}, fail)
    expect(textOf(cpuTile())).toMatch(/^25 % busy/)
    expect(paths(cpuTile())).toHaveLength(0)
    expect(link(cpuTile())).not.toBeNull()
    expect(chartsFailed()).toBeDefined()
    expect(chartsFailed()!.getAttribute('role')).toBeNull()
    expect(note()).toBeUndefined()
  },
)

test('NC130.25: a history that fails later keeps the last drawing while the figures go on; a good answer brings the note back', async () => {
  let n = 0
  const ctx = await open({
    metrics: () =>
      reply(200, sample({ cpu: { busyPermille: ++n === 1 ? 250 : 900 } })),
  })
  const before = avgPaths(cpuTile())[0]!.getAttribute('d')
  ctx.history.answer = FAIL
  await tick(5000)
  expect(avgPaths(cpuTile())[0]!.getAttribute('d')).toBe(before)
  expect(textOf(cpuTile())).toMatch(/^90 % busy/)
  expect(chartsFailed()).toBeDefined()
  ctx.history.answer = good
  await tick(5000)
  expect(chartsFailed()).toBeUndefined()
  expect(note()).toBeDefined()
})

test('NC130.25: a metrics read that fails alone keeps the figures while the charts go on, with no word about the charts', async () => {
  let n = 0
  const ctx = await open({
    metrics: () => (++n === 1 ? reply(200, sample()) : FAIL()),
  })
  ctx.history.answer = () => ALL(1000)
  await tick(5000)
  expect(textOf(cpuTile())).toMatch(/^25 % busy/)
  expect(Math.min(...coords(avgPaths(cpuTile())[0]!).y)).toBe(0)
  expect(chartsFailed()).toBeUndefined()
})

test('NC130.25: an older charts answer that lands after a newer Read again’s does not paint', async () => {
  const gate = deferred()
  let n = 0
  await open({}, () => {
    n += 1
    return n === 2 ? gate.promise : ALL(n === 1 ? 500 : 1000)
  })
  await tick(5000)
  fireEvent.click(
    within(main()).getByRole('button', { name: en('read-again') }),
  )
  await settle()
  const newer = avgPaths(cpuTile())[0]!.getAttribute('d')
  expect(coords(avgPaths(cpuTile())[0]!).y[0]).toBe(0)
  await act(async () => {
    gate.resolve(ALL(500))
  })
  await settle()
  expect(avgPaths(cpuTile())[0]!.getAttribute('d')).toBe(newer)
})

test('NC130.26: metrics unavailable: the sentence, no tile, no note, no link to a metric and no read again', async () => {
  const ctx = await open({ metrics: DOWN }, DOWN)
  expect(paragraph(en('node-usage-unavailable'))).toBeDefined()
  expect(tiles()).toEqual([])
  expect(note()).toBeUndefined()
  expect(chartsFailed()).toBeUndefined()
  expect(main().querySelector('a[href^="#/metrics"]')).toBeNull()
  const sent = counts(ctx)
  await tick(60_000)
  expect(counts(ctx)).toEqual(sent)
})

test.each([
  [
    'no sample yet',
    { ...METRICS, readAt: null, gpus: [] },
    'node-usage-no-sample',
  ],
  ['failed', null, 'node-usage-failed'],
])(
  'NC130.26: %s at arrival: its sentence, no tile, no note; the poll brings the tiles',
  async (_name, first, key) => {
    let n = 0
    await open({
      metrics: () =>
        ++n > 1
          ? reply(200, sample())
          : first === null
            ? FAIL()
            : reply(200, first),
    })
    expect(paragraph(en(key))).toBeDefined()
    expect(tiles()).toEqual([])
    expect(note()).toBeUndefined()
    await tick(5000)
    expect(tiles()).toHaveLength(6)
  },
)

// ── NC130.19: a figure without a reading ────────────────────────────────

test.each([
  [
    'card-idle',
    { busyPermille: null, busyReason: 'card-idle' },
    'node-gpu-idle',
  ],
  [
    'busy-read-failed',
    { busyPermille: null, busyReason: 'busy-read-failed' },
    'node-gpu-use-read-failed',
  ],
  [
    'an unknown reason',
    { busyPermille: null, busyReason: 'busy-whatever' },
    'node-gpu-use-read-failed',
  ],
  [
    'sensor-pending',
    { busyPermille: null, busyReason: 'sensor-pending' },
    'node-sensor-pending',
  ],
  [
    'both fields null',
    { busyPermille: null, busyReason: null },
    'node-sensor-pending',
  ],
  [
    'both fields missing',
    { busyPermille: undefined, busyReason: undefined },
    'node-sensor-pending',
  ],
])(
  'NC130.19: Use with %s shows muted words and no zero; the chart and the link stay',
  async (_name, fields, key) => {
    await open({ metrics: oneCard({ ...fields, tempC: null }) })
    const use = tile(CARD1, USE)
    expect(mutedOf(use)).toBe(en(key))
    expect(textOf(use)).toBe(en(key))
    expect(textOf(use)).not.toContain('%')
    expect(avgPaths(use).length).toBeGreaterThan(0)
    expect(link(use).getAttribute('href')).toBe(`#/metrics/gpu/${PCI[0]}`)
  },
)

test.each([1500, -1, '420'])(
  'NC130.19: a busyPermille of %j is no reading: words, never a percentage',
  async (busyPermille) => {
    await open({ metrics: oneCard({ busyPermille }) })
    const use = tile(CARD1, USE)
    expect(mutedOf(use)).not.toBeNull()
    expect(textOf(use)).not.toContain('%')
  },
)

test('NC130.19: a memory read that failed says so on its tile, which keeps its link', async () => {
  await open({
    metrics: oneCard({
      totalMib: null,
      usedMib: null,
      reason: 'memory-read-failed',
    }),
    devices: { probedAt: null, devices: [] },
  })
  // No card has a memory reading: probe mode, where no Memory tile shows.
  expect(tilesUnder(main(), CARD1).map(labelOf)).toEqual([USE])
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({
    metrics: sample({
      gpus: [
        card(PCI[0]!, {
          totalMib: null,
          usedMib: null,
          reason: 'memory-read-failed',
          vramTempC: null,
        }),
        card(PCI[1]!),
      ],
    }),
  })
  const memory = tile(CARD1, MEMORY)
  expect(mutedOf(memory)).toBe(en('node-gpu-memory-read-failed'))
  expect(textOf(memory)).not.toContain('MiB used of')
  expect(link(memory)).not.toBeNull()
})

test('NC130.19: no source: no tile for it, the memory keeps its row in the value list; a card with neither has no grid', async () => {
  const none = {
    totalMib: null,
    usedMib: null,
    reason: 'memory-no-source',
    busyPermille: null,
    busyReason: 'busy-no-source',
  }
  await open({
    metrics: sample({ gpus: [card(PCI[0]!, none), card(PCI[1]!)] }),
  })
  expect(tilesUnder(main(), CARD1)).toEqual([])
  const head = within(main()).getByRole('heading', { level: 3, name: CARD1 })
  const list = head.nextElementSibling!
  expect(list.matches('dl.assets'), 'no grid between them').toBe(true)
  expect(list.querySelector('dt')!.textContent).toBe(MEMORY)
  expect(list.querySelector('dd')!.textContent).toBe(
    en('node-gpu-memory-no-source'),
  )
  expect(tilesUnder(main(), CARD2).map(labelOf)).toEqual([USE, MEMORY])
})

/** Every temperature field of the sample given the same value and reason. */
const temps = (value: unknown, reason: unknown) =>
  sample({
    gpus: [
      card(PCI[0]!, {
        tempC: value,
        tempReason: reason,
        vramTempC: value,
        vramTempReason: reason,
      }),
    ],
    cpuTempC: value,
    cpuTempReason: reason,
    ramTempC: value,
    ramTempReason: reason,
  })
const figureLines = () => [
  textOf(tile(system(), CPU)),
  textOf(tile(system(), RAM)),
  textOf(tile(CARD1, USE)),
  textOf(tile(CARD1, MEMORY)),
]
const BARE = [
  '25 % busy',
  en('node-memory-used', '21000', '65536'),
  '42 % busy',
  en('node-memory-used', '2210', '32624'),
]

test.each([
  ['temperature-no-source'],
  ['card-idle'],
  ['sensor-pending'],
  [null],
  [undefined],
])(
  'NC130.19: a temperature absent for %s shows nothing beside any figure',
  async (reason) => {
    await open({
      metrics: temps(reason === undefined ? undefined : null, reason),
    })
    expect(figureLines()).toEqual(BARE)
  },
)

test.each(['temperature-read-failed', 'temperature-whatever'])(
  'NC130.19: %s is said beside each figure',
  async (reason) => {
    await open({ metrics: temps(null, reason) })
    figureLines().forEach((line, i) => {
      expect(line.startsWith(BARE[i]!), line).toBe(true)
      expect(line.slice(BARE[i]!.length).trim()).toBe(en('node-temp-failed'))
    })
  },
)

test('NC130.19: a temperature that is no number is never written in degrees', async () => {
  await open({ metrics: temps('hot', null) })
  for (const line of figureLines()) expect(line).not.toContain('°C')
})

test('NC130.19: in probe mode a card keeps its Use tile and has no Memory tile', async () => {
  await open({
    metrics: sample({
      gpus: PCI.map((pci) =>
        card(pci, {
          totalMib: null,
          usedMib: null,
          reason: 'memory-no-source',
        }),
      ),
    }),
  })
  expect(tilesUnder(main(), CARD1).map(labelOf)).toEqual([USE])
  expect(tilesUnder(main(), system()).map(labelOf)).toEqual([CPU, RAM])
})

// ── NC130.14 to .18: the page ───────────────────────────────────────────

test('NC130.14: the h2s are Speeds (138 SP138.5), System, GPUs, the account and Engines; no history section and no range', async () => {
  await open()
  expect(
    [...main().querySelectorAll('h2')].map((h) => h.textContent?.trim()),
  ).toEqual([
    // 138 SP138.5: Speeds before System.
    en('speeds-title'),
    'System',
    en('node-gpus'),
    en('hf-title'),
    en('node-engines'),
  ])
  expect(main().textContent).not.toContain('Usage history')
  expect(within(main()).queryByRole('radio')).toBeNull()
})

test('NC130.15 (as 138 SP138.5): under System the stale line, the muted note, then the CPU and RAM tiles; the live row is above it', async () => {
  await open()
  const head = within(main()).getByRole('heading', { name: 'System' })
  expect(
    head.compareDocumentPosition(main().querySelector('.usage-updated')!) &
      Node.DOCUMENT_POSITION_PRECEDING,
  ).toBeTruthy()
  const order = [
    main().querySelector('.stale-state')!,
    note()!,
    ...tilesUnder(main(), 'System'),
  ]
  expect(tilesUnder(main(), 'System').map(labelOf)).toEqual([CPU, RAM])
  expect(note()!.classList.contains('muted')).toBe(true)
  let last: Element = head
  for (const el of order) {
    expect(
      last.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
      el.outerHTML.slice(0, 80),
    ).toBeTruthy()
    last = el
  }
})

test('NC130.16: each card: its h3, the Use and Memory tiles, then the value list without a Memory row', async () => {
  await open()
  for (const heading of [CARD1, CARD2]) {
    expect(tilesUnder(main(), heading).map(labelOf)).toEqual([USE, MEMORY])
    const head = within(main()).getByRole('heading', { name: heading })
    const grid = head.nextElementSibling!
    expect(grid.querySelectorAll('div.metric')).toHaveLength(2)
    const list = grid.nextElementSibling!
    expect(list.matches('dl.assets')).toBe(true)
    expect([...list.querySelectorAll('dt')].map((d) => d.textContent)).toEqual([
      en('node-gpu-vendor'),
      en('node-gpu-pci'),
      en('node-gpu-driver'),
      en('node-gpu-vulkan'),
    ])
  }
})

test.each([
  ['a card no row has', HOST, [PCI[0]!, PCI[1]!, LOOSE], [LOOSE]],
  [
    'every card when the node has no gpus',
    { ...NODE, gpus: null, nodeInfo: { key: 'client-unavailable', args: [] } },
    [PCI[0]!, LOOSE],
    [PCI[0]!, LOOSE],
  ],
])(
  'NC130.16: %s is a block of its own after them: an h3 by address and its tiles, no value list, nothing of it under System',
  async (_name, node, pcis, loose) => {
    await open(
      { metrics: sample({ gpus: pcis.map((p) => card(p)) }) },
      good,
      node,
    )
    expect(tilesUnder(main(), 'System').map(labelOf)).toEqual([CPU, RAM])
    for (const pci of loose) {
      const heading = en('node-usage-gpu-pci', pci)
      expect(tilesUnder(main(), heading).map(labelOf)).toEqual([USE, MEMORY])
      const head = within(main()).getByRole('heading', {
        level: 3,
        name: heading,
      })
      expect(
        head.nextElementSibling!.nextElementSibling?.matches('dl'),
      ).not.toBe(true)
      expect(link(tile(heading, USE)).textContent).toContain(heading)
    }
  },
)

test('NC130.17: a tile is the name, the figure with its temperature, the hidden drawing, and no meter', async () => {
  await open()
  const lines = [
    [system(), CPU, /^25 % busy\s*58 °C$/],
    [system(), RAM, /^21000 MiB used of 65536 MiB$/],
    [CARD1, USE, /^42 % busy\s*61 °C$/],
    [CARD1, MEMORY, /^2210 MiB used of 32624 MiB\s*70 °C$/],
  ] as const
  for (const [under, label, figures] of lines) {
    const t = tile(under, label)
    expect(
      [...t.children]
        .map((c) => c.className.toString().split(' ')[0])
        .slice(0, 2),
    ).toEqual(['metric-name', 'metric-figures'])
    expect(t.children).toHaveLength(3)
    expect(textOf(t)).toMatch(figures)
    expect(drawing(t).getAttribute('aria-hidden')).toBe('true')
    expect(t.querySelector('[role="meter"]')).toBeNull()
  }
})

test('NC130.17: use is per mille / 10 rounded and memory is clamped to its total', async () => {
  await open({ metrics: oneCard({ busyPermille: 255, usedMib: 40000 }) })
  expect(textOf(tile(CARD1, USE))).toMatch(/^26 % busy/)
  expect(textOf(tile(CARD1, MEMORY))).toMatch(/^32624 MiB used of 32624 MiB/)
})

// ── NC130.20: the drawing ───────────────────────────────────────────────

test('NC130.20: 60 points on a fixed scale: 0 to 100 % for CPU and Use, 0 to the sample total for memory; an average line and its fill, no edges', async () => {
  await open()
  const want = [
    [system(), CPU, 50],
    [system(), RAM, 75],
    [CARD1, USE, 75],
    [CARD1, MEMORY, 50],
  ] as const
  for (const [under, label, y] of want) {
    const t = tile(under, label)
    const d = drawing(t)
    const svg = d.matches('svg') ? d : d.querySelector('svg')!
    expect(svg.getAttribute('viewBox'), label).toBe('0 0 60 100')
    expect(avgPaths(t), label).toHaveLength(1)
    expect(new Set(coords(avgPaths(t)[0]!).y), label).toEqual(new Set([y]))
    const fill = t.querySelector('path.node-history-band')!
    expect(Math.max(...coords(fill).y), `${label}: down to 0`).toBe(100)
    expect(t.querySelector('.node-history-edge')).toBeNull()
  }
})

test('NC130.20: a gap, the last bucket included, draws nothing: no bridge, no zero', async () => {
  await open({}, () =>
    history(series('cpu', (i) => (i === 30 || i === 59 ? null : 500))),
  )
  const runs = avgPaths(cpuTile()).map((p) => coords(p))
  expect(runs.map((r) => [Math.min(...r.x), Math.max(...r.x)])).toEqual([
    [0, 30],
    [31, 59],
  ])
  expect(runs.flatMap((r) => r.y).every((y) => y === 50)).toBe(true)
})

test.each([
  ['no such series', () => history()],
  ['no point', () => history(series('cpu', () => null))],
])('NC130.20: %s is the empty frame', async (_name, answer) => {
  await open({}, answer)
  expect(drawing(cpuTile()).getAttribute('aria-hidden')).toBe('true')
  expect(paths(cpuTile())).toHaveLength(0)
})

// ── NC130.22 to .24: the link, quiet ────────────────────────────────────

test('NC130.22: one link a tile, its name, address and window; no rel, no first icon', async () => {
  await open({
    metrics: sample({ gpus: [...PCI, LOOSE].map((p) => card(p)) }),
  })
  const opens = `${en('node-chart-history')} ${en('logs-opens-window')}`
  const dashed = (pci: string) => pci.replace(/[:.]/g, '-')
  const want = [
    [`${CPU} ${opens}`, '#/metrics/cpu', 'private-ai-metric-cpu'],
    [`${RAM} ${opens}`, '#/metrics/ram', 'private-ai-metric-ram'],
    ...[...PCI, LOOSE].flatMap((pci, i) => {
      const card =
        pci === LOOSE
          ? en('node-usage-gpu-pci', pci)
          : en('node-gpu-title-unnamed', String(i + 1))
      return [
        [
          `${card} ${USE} ${opens}`,
          `#/metrics/gpu/${pci}`,
          `private-ai-metric-gpu-${dashed(pci)}`,
        ],
        [
          `${card} ${MEMORY} ${opens}`,
          `#/metrics/vram/${pci}`,
          `private-ai-metric-vram-${dashed(pci)}`,
        ],
      ]
    }),
  ]
  expect(tiles()).toHaveLength(want.length)
  want.forEach(([name, href, target], i) => {
    const a = within(tiles()[i]!).getByRole('link', { name: name! })
    expect(a.getAttribute('href')).toBe(href)
    expect(a.getAttribute('target')).toBe(target)
    expect(a.getAttribute('rel')).toBeNull()
    expect(
      a.querySelectorAll('svg'),
      'the external-link icon alone',
    ).toHaveLength(1)
  })
})

test('NC130.22: a click opens the popup of the log link and is not followed', async () => {
  await open()
  const focus = vi.fn()
  const opened = vi
    .spyOn(window, 'open')
    .mockReturnValue({ focus } as unknown as Window)
  const kept = fireEvent.click(link(cpuTile()))
  expect(opened).toHaveBeenCalledWith(
    '#/metrics/cpu',
    'private-ai-metric-cpu',
    'popup,width=960,height=640',
  )
  expect(focus).toHaveBeenCalled()
  expect(kept, 'preventDefault').toBe(false)
})

test('NC130.23, .24: one Tab stop a tile; a poll keeps the link element and its focus, adds no live region, says nothing', async () => {
  await open()
  for (const t of tiles())
    expect(
      t.querySelectorAll('a[href], button, input, summary, [tabindex]'),
    ).toHaveLength(1)
  const regions = () => [
    ...main().querySelectorAll('[role="status"],[role="alert"],[aria-live]'),
  ]
  const before = regions()
  const said = before.map((r) => r.textContent)
  const a = link(cpuTile())
  const name = a.textContent
  a.focus()
  await tick(5000)
  await tick(5000)
  expect(link(cpuTile())).toBe(a)
  expect(document.activeElement).toBe(a)
  expect(a.textContent, 'no figure in the name').toBe(name)
  expect(regions()).toEqual(before)
  expect(regions().map((r) => r.textContent)).toEqual(said)
})

test('NC130.24: a later poll with another figure changes the figure and not the link', async () => {
  let n = 0
  await open({
    metrics: () =>
      reply(200, sample({ cpu: { busyPermille: ++n === 1 ? 250 : 900 } })),
  })
  const a = link(cpuTile())
  a.focus()
  await tick(5000)
  expect(textOf(cpuTile())).toMatch(/^90 % busy/)
  expect(link(cpuTile())).toBe(a)
  expect(document.activeElement).toBe(a)
})

// ── NC130.27, .28: copy and tab order ───────────────────────────────────

test('NC130.27: Copy this page writes each tile’s label and its figure and temperature, none of the hidden words, not the switch or the note', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  await open()
  await act(async () => {})
  fireEvent.click(within(main()).getByRole('button', { name: en('page-copy') }))
  await settle()
  const lines = writeText.mock.calls[0]![0].split('\n')
  const after = (label: string, from = 0) => {
    const at = lines.indexOf(label, from)
    expect(at, label).toBeGreaterThanOrEqual(0)
    return lines[at + 1]!
  }
  expect(after(CPU)).toMatch(/^25 % busy\s+58 °C$/)
  expect(after(RAM)).toBe(en('node-memory-used', '21000', '65536'))
  const card1 = lines.indexOf(CARD1)
  expect(after(USE, card1)).toMatch(/^42 % busy\s+61 °C$/)
  expect(after(MEMORY, card1)).toMatch(/^2210 MiB used of 32624 MiB\s+70 °C$/)
  const all = lines.join('\n')
  for (const gone of [
    en('node-chart-history'),
    en('logs-opens-window'),
    en('node-charts-note'),
    en('node-usage-live'),
  ])
    expect(all).not.toContain(gone)
})

test('NC130.28: Tab goes Read again, Copy this page, Live updates, CPU, RAM, each card’s Use and Memory, then the account', async () => {
  await open()
  const tabbable = [
    ...main().querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), summary, [tabindex="0"]',
    ),
  ]
  const want = [
    within(main()).getByRole('button', { name: en('read-again') }),
    within(main()).getByRole('button', { name: en('page-copy') }),
    liveSwitch(),
    // 138 SP138.15: Speed history, then System's tiles.
    main().querySelector('a[href="#/speeds"]'),
    link(cpuTile()),
    link(tile(system(), RAM)),
    ...[CARD1, CARD2].flatMap((c) => [
      link(tile(c, USE)),
      link(tile(c, MEMORY)),
    ]),
  ]
  expect(tabbable.slice(0, want.length)).toEqual(want)
  const hf = within(main()).getByRole('heading', { name: en('hf-title') })
  for (const el of tabbable.slice(want.length))
    expect(
      hf.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
})

// ── .18, .20, .23: the sheet's text ─────────────────────────────────────

const SHEET = rulesOf(
  readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
)
const metricRules = SHEET.filter((r) => /\.metric/.test(r.selector))
const has = (selector: RegExp, prop: string, value: RegExp) =>
  metricRules.some(
    (r) => selector.test(r.selector) && value.test(declOf(r.body, prop) ?? ''),
  )

test.each([
  [
    '.18: the grid is auto-filled columns of 20rem at least',
    () =>
      SHEET.some(
        (r) =>
          /metric/.test(r.selector) &&
          declOf(r.body, 'grid-template-columns') ===
            'repeat(auto-fill, minmax(min(100%, 20rem), 1fr))' &&
          declOf(r.body, 'gap') === 'var(--space-5)',
      ),
  ],
  [
    '.23: the link’s ::after covers the tile',
    () =>
      has(/a::after|::after/, 'position', /^absolute$/) &&
      has(/\.metric$/, 'position', /^relative$/),
  ],
  [
    '.23: the focus ring is around the whole tile',
    () => has(/focus-visible/, 'outline', /./),
  ],
  [
    '.23: hover turns the frame to the accent',
    () => has(/:hover/, 'border-color', /var\(--accent\)/),
  ],
  ['.17: the drawing is 3rem high', () => has(/./, 'height', /^3rem$/)],
  [
    '.20: forced colours draw in CanvasText',
    () => metricRules.some((r) => r.inAt && /CanvasText/.test(r.body)),
  ],
  [
    '.20: the chart moves with no transition',
    () =>
      metricRules.length > 0 &&
      metricRules.every((r) => declOf(r.body, 'transition') === undefined),
  ],
  [
    '.29: the frame is 1px of --control',
    () => has(/^\.metric-plot$/, 'border', /^1px solid var\(--control\)$/),
  ],
  [
    '.30: the drawing sits at the bottom of its tile',
    () => has(/^\.metric-plot$/, 'margin-top', /^auto$/),
  ],
])('NC130%s', (_name, holds) => {
  expect(holds()).toBe(true)
})

// ── Sections 7 and 8: the strings and the UX check ──────────────────────

test('NC130 section 7: en_US.json holds slice B’s texts and not the three removed keys', () => {
  const table = strings as Record<string, string>
  for (const key of [
    'node-usage-title',
    'node-charts-note',
    'node-charts-failed',
    'node-chart-history',
    'node-gpu-idle',
    'node-gpu-use-read-failed',
    'node-sensor-pending',
    'node-temp-failed',
  ])
    expect(table[key], key).toBe(en(key))
  for (const key of [
    'node-history-title',
    'node-gpu-memory-host',
    'node-gpu-memory-host-unnamed',
  ])
    expect(table[key], key).toBeUndefined()
})

const ux = (file: string) =>
  readFileSync(join(import.meta.dirname, '..', 'ux', file), 'utf8')

test.each([
  'node-charts',
  'node-charts-idle',
  'node-charts-failed',
  'node-charts-none',
  'node-charts-pending',
  'node-charts-gaps',
  'metric-cpu',
  'metric-gpu',
  'metric-ram',
  'metric-figures',
  'metric-lost',
  'metric-session-ended',
  'metric-empty',
  'metric-failed',
  'metric-unavailable',
  'metric-unknown',
])('NC130 section 8: fe/ux/check.js has the state %s', (name) => {
  expect(ux('check.js')).toContain(`name: '${name}',`)
})

test('NC130 section 8: the old history states are gone and the stub takes sensors=', () => {
  expect(ux('check.js')).not.toMatch(/name: 'node-history/)
  expect(ux('stub.py')).toContain('"sensors"')
})
