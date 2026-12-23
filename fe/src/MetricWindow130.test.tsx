// fe/briefs/130-node-live-charts.md, slice A (NC130.1 to .13): the metric
// window, one metric's history in a window of its own. "NC130.n" is the
// brief's criterion n. jsdom draws no boxes and applies no sheet: the layout
// of .8 is pinned as the sheet's text, its geometry is the UX check's.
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
  NODE,
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import { showTab, signIn } from './test/logWindow.ts'

const PCI = '0000:03:00.0'
const PCI2 = '0000:07:00.0'
const HOST = {
  ...NODE,
  gpus: [
    { ...GPUS[0]!, pci: PCI, name: 'AMD Radeon AI PRO R9700' },
    { ...GPUS[0]!, pci: PCI2, name: null },
  ],
}
const NOW = Date.parse('2026-12-23T10:00:00Z')
const T0 = NOW / 1000 - 3600
const STEPS: Record<string, number> = {
  '1h': 5,
  '4h': 20,
  '24h': 120,
  '7d': 900,
  '30d': 3600,
}

type Triple = [min: number, avg: number, max: number]
/** Per mille for a use, MiB for a memory, whole degrees for a temperature. */
const USE: Triple[] = [
  [100, 200, 300],
  [300, 400, 500],
  [500, 600, 900],
]
const MEM: Triple[] = [
  [1000, 2000, 3000],
  [2000, 4000, 6000],
]
const TEMP: Triple[] = [
  [40, 50, 60],
  [55, 60, 70],
]
const dataOf = (series: string): Triple[] =>
  series.includes('temp')
    ? TEMP
    : series === 'ram' || series.startsWith('vram:')
      ? MEM
      : USE

function history(series: string, range: string, data = dataOf(series)) {
  const step = STEPS[range]!
  return reply(200, {
    range,
    step,
    series:
      data.length === 0
        ? []
        : [
            {
              name: series,
              points: data.map(([min, avg, max], i) => ({
                t: T0 + i * step,
                min,
                avg,
                max,
              })),
            },
          ],
  })
}

const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })
const FAIL = refusal(502, 'client-other')
const DOWN = refusal(503, 'metrics-unavailable')
const ENDED = refusal(401, 'session-required')

type Read = { series: string; range: string; poll: boolean; query: string }
type Answer = (read: Read) => Response | Promise<Response>
const good: Answer = (r) => history(r.series, r.range)

/** The fake bff with the history answered by the query. `answer` can be
 * changed while the page runs; `reads` is every history read, `paths` every
 * request. */
function wire(answer: Answer, options: BffOptions) {
  const bff = fakeBff({ node: HOST, ...options })
  const inner = bff.fetch
  const ctx = { bff, answer, reads: [] as Read[], paths: [] as string[] }
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      ctx.paths.push(path)
      if (!path.startsWith('/api/node/metrics/history'))
        return inner(input, init)
      // The server reads `%3A` as `:` and decodes nothing else.
      const query = (path.split('?')[1] ?? '').replace(/%3A/gi, ':')
      const pairs = query.split('&').map((p) => p.split('='))
      const get = (k: string) => pairs.find(([n]) => n === k)?.[1] ?? ''
      const read = {
        series: get('series'),
        range: get('range'),
        poll: get('poll') === '1',
        query: pairs
          .map((p) => p.join('='))
          .sort()
          .join('&'),
      }
      ctx.reads.push(read)
      return Promise.resolve(ctx.answer(read))
    }),
  )
  return ctx
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  vi.setSystemTime(NOW)
})

afterEach(() => {
  cleanup()
  dialogs.restore()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(document, 'hidden')
  startAt('')
})

async function settle(times = 8) {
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

async function open(
  hash: string,
  answer: Answer = good,
  options: BffOptions = {},
) {
  startAt(hash)
  const ctx = wire(answer, options)
  render(<App />)
  await settle()
  return ctx
}

const main = () => screen.getByRole('main')
const h1 = () => within(main()).getByRole('heading', { level: 1 })
const sections = () => [...main().querySelectorAll('section')]
const names = () => sections().map((s) => s.querySelector('h2')?.textContent)
const chart = (name: string): HTMLElement => {
  const found = sections().find(
    (s) => s.querySelector('h2')?.textContent === name,
  )
  expect(found, `the chart ${name}`).toBeDefined()
  return found!
}
const use = () => chart(en('node-gpu-use-label'))
const memory = () => chart(en('node-gpu-memory-label'))
const temperature = () => chart(en('metric-temperature'))
const summary = (c: HTMLElement) =>
  c.querySelector('h2')!.nextElementSibling!.textContent
const axis = (c: HTMLElement) =>
  c.querySelector('.node-history-axis-top')!.textContent
const radio = (range: string) =>
  within(main()).getByRole('radio', {
    name: en(`node-history-range-${range}`),
  }) as HTMLInputElement
async function pick(range: string) {
  fireEvent.click(radio(range))
  await settle()
}
const live = () =>
  within(main()).getByRole('switch', {
    name: en('node-usage-live'),
  }) as HTMLInputElement
async function toggleLive() {
  fireEvent.click(live())
  await settle()
}
const readAgain = () =>
  within(main()).getByRole('button', { name: en('read-again') })
const strip = () =>
  main().querySelector('.logs-strip [role="status"]')!.textContent
const clock = (ms: number) =>
  new Date(ms).toLocaleTimeString(undefined, { timeStyle: 'medium' })
const updated = (ms: number) => en('node-usage-updated', clock(ms))
const updatedLine = () =>
  [...main().querySelectorAll('p')].find((p) =>
    p.textContent?.startsWith(en('node-usage-updated', '')),
  )!
const queries = (reads: Read[]) => reads.map((r) => r.query).sort()
const pair = (series: string, temp: string, range: string, poll = false) =>
  [series, temp]
    .map((s) => `${poll ? 'poll=1&' : ''}range=${range}&series=${s}`)
    .sort()

// ── .1 Addresses ────────────────────────────────────────────────────────

test.each([
  '#/metrics/none',
  '#/metrics/disk',
  '#/metrics/',
  '#/metrics/cpu/x',
  '#/metrics/gpu',
  '#/metrics/vram/',
  '#/metrics/gpu/nonsense',
  `#/metrics/gpu/${PCI}/x`,
  '#/metrics/gpu/%zz',
  // The server takes lower-case hex only (`valid_pci`, node_sample.rs).
  '#/metrics/gpu/0000:0A:00.0',
  '#/metrics/vram/0000%3A0A%3A00.0',
])(
  'NC130.1: %s has its own h1, the message and the way home, and asks no metrics',
  async (hash) => {
    const { paths } = await open(hash)
    expect(h1().textContent).toBe(en('metric-unknown-title'))
    expect(document.title).toBe(en('page-title', en('metric-unknown-title')))
    expect(within(main()).queryByText(en('metric-unknown'))).not.toBeNull()
    const home = within(main()).getByRole('link', {
      name: en('not-found-home'),
    })
    expect(home.getAttribute('href')).toBe('#/')
    await tick(60_000)
    expect(paths.filter((p) => p.startsWith('/api/node/metrics'))).toEqual([])
  },
)

test('NC130.1: the bare #/metrics is rewritten in place to #/node', async () => {
  const before = window.history.length
  await open('#/metrics')
  expect(window.location.hash).toBe('#/node')
  expect(window.history.length).toBe(before)
  expect(
    screen.queryByRole('navigation', { name: en('nav-label') }),
  ).not.toBeNull()
})

test.each(['gpu', 'vram'])(
  'NC130.1: #/metrics/%s/<pci> takes escaped colons',
  async (kind) => {
    const { reads } = await open(`#/metrics/${kind}/0000%3A03%3A00.0`)
    expect(reads.map((r) => r.series)).toContain(`${kind}:${PCI}`)
    expect(h1().textContent).toContain(
      en('node-gpu-title', '1', HOST.gpus[0]!.name!),
    )
  },
)

// ── .2 No shell ─────────────────────────────────────────────────────────

test('NC130.2: one main with the metric and nothing else', async () => {
  await open('#/metrics/cpu')
  expect(screen.getAllByRole('main')).toHaveLength(1)
  expect(h1().textContent).toBe(en('node-usage-cpu'))
  for (const role of ['banner', 'navigation', 'contentinfo'])
    expect(screen.queryByRole(role), role).toBeNull()
  for (const sel of ['.skip-link', '.menu-button', '.session', '.banner'])
    expect(document.querySelector(sel), sel).toBeNull()
})

test('NC130.2: signed out, the sign-in page, and after it the same address shows the metric', async () => {
  await open('#/metrics/cpu', good, { session: 'signed-out' })
  signIn(main())
  await settle()
  expect(window.location.hash).toBe('#/metrics/cpu')
  expect(h1().textContent).toBe(en('node-usage-cpu'))
  expect(names()).toEqual([en('node-gpu-use-label'), en('metric-temperature')])
})

// ── .3 Name ─────────────────────────────────────────────────────────────

test.each([
  ['#/metrics/cpu', () => en('node-usage-cpu')],
  ['#/metrics/ram', () => en('node-usage-ram')],
  [
    `#/metrics/gpu/${PCI}`,
    () => en('metric-gpu-use', en('node-gpu-title', '1', HOST.gpus[0]!.name!)),
  ],
  [
    `#/metrics/vram/${PCI2}`,
    () => en('metric-gpu-memory', en('node-gpu-title-unnamed', '2')),
  ],
  [
    '#/metrics/gpu/0000:99:00.0',
    () => en('metric-gpu-use', en('node-usage-gpu-pci', '0000:99:00.0')),
  ],
])(
  'NC130.3: %s is named by its h1, which takes the focus, and by the title',
  async (hash, name) => {
    await open(hash)
    expect(h1().textContent).toBe(name())
    expect(document.activeElement).toBe(h1())
    expect(document.title).toBe(en('page-title', name()))
  },
)

test('NC130.3: a failed /api/node names the card by its address and keeps the charts', async () => {
  await open(`#/metrics/vram/${PCI}`, good, { node: FAIL })
  expect(h1().textContent).toBe(
    en('metric-gpu-memory', en('node-usage-gpu-pci', PCI)),
  )
  expect(names()).toContain(en('node-gpu-memory-label'))
})

test('NC130.3: a card holds the loading status, with no name, until /api/node answered', async () => {
  const held = deferred()
  await open(`#/metrics/gpu/${PCI}`, good, { node: () => held.promise })
  expect(within(main()).queryByRole('heading', { level: 1 })).toBeNull()
  expect(
    within(main())
      .getAllByRole('status')
      .some((s) => s.textContent !== ''),
  ).toBe(true)
  await act(async () => held.resolve(reply(200, HOST)))
  await settle()
  expect(h1().textContent).toBe(
    en('metric-gpu-use', en('node-gpu-title', '1', HOST.gpus[0]!.name!)),
  )
})

// ── .4 Reads at arrival ─────────────────────────────────────────────────

test.each([
  ['cpu', 'cpu', 'cpu-temp', []],
  ['ram', 'ram', 'ram-temp', ['/api/node/metrics']],
  [`gpu/${PCI}`, `gpu:${PCI}`, `gpu-temp:${PCI}`, ['/api/node']],
  [
    `vram/${PCI}`,
    `vram:${PCI}`,
    `vram-temp:${PCI}`,
    ['/api/node', '/api/node/metrics'],
  ],
])(
  'NC130.4: #/metrics/%s reads its two series at 1 h without poll, and only what it shows',
  async (route, series, temp, others) => {
    const { reads, paths } = await open(`#/metrics/${route}`)
    expect(queries(reads)).toEqual(pair(series, temp, '1h'))
    expect(paths.filter((p) => !p.includes('/metrics/history')).sort()).toEqual(
      ['/api/session', ...others].sort(),
    )
  },
)

test('NC130.4: the two history answers are taken together: no chart until both are in', async () => {
  const held = deferred()
  await open('#/metrics/cpu', (r) =>
    r.series === 'cpu-temp' ? held.promise : good(r),
  )
  expect(sections()).toEqual([])
  await act(async () => held.resolve(history('cpu-temp', '1h')))
  await settle()
  expect(sections()).toHaveLength(2)
})

// ── .5 The bar ──────────────────────────────────────────────────────────

test('NC130.5: the bar is first in main: h1, the ranges, Updated, Live updates, in that order', async () => {
  await open('#/metrics/cpu')
  const bar = main().firstElementChild as HTMLElement
  const order = [
    within(bar).getByRole('heading', { level: 1 }),
    radio('1h'),
    radio('30d'),
    updatedLine(),
    live(),
  ]
  for (const el of order) expect(bar.contains(el), el.outerHTML).toBe(true)
  for (let i = 1; i < order.length; i++)
    expect(
      order[i - 1]!.compareDocumentPosition(order[i]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `item ${i} after item ${i - 1}`,
    ).toBeTruthy()
  expect(bar.querySelector('section')).toBeNull()
})

test('NC130.5: five ranges with 1 hour checked, their legend hidden, the switch On, Updated at the answer', async () => {
  await open('#/metrics/cpu')
  const set = radio('1h').closest('fieldset')!
  const legend = set.querySelector('legend')!
  expect(legend.textContent).toBe(en('node-history-range'))
  expect(
    legend.matches('.visually-hidden') ||
      legend.querySelector('.visually-hidden') !== null,
  ).toBe(true)
  expect(
    [...set.querySelectorAll('input')].map((i) => [
      i.labels![0]!.textContent,
      i.checked,
    ]),
  ).toEqual(
    Object.keys(STEPS).map((r) => [en(`node-history-range-${r}`), r === '1h']),
  )
  expect(live().checked).toBe(true)
  expect(updatedLine().textContent).toBe(updated(NOW))
})

// ── .6 Charts ───────────────────────────────────────────────────────────

test.each([
  ['cpu', 'node-gpu-use-label'],
  ['ram', 'node-gpu-memory-label'],
  [`gpu/${PCI}`, 'node-gpu-use-label'],
  [`vram/${PCI}`, 'node-gpu-memory-label'],
])(
  'NC130.6: #/metrics/%s has its chart and then Temperature, each a section with an h2',
  async (route, first) => {
    await open(`#/metrics/${route}`)
    expect(names()).toEqual([en(first), en('metric-temperature')])
  },
)

test('NC130.6: a temperature with no series has no second chart and no words for it', async () => {
  await open('#/metrics/ram', (r) =>
    r.series === 'ram-temp' ? history(r.series, r.range, []) : good(r),
  )
  expect(names()).toEqual([en('node-gpu-memory-label')])
  expect(within(main()).queryByText(en('node-history-empty'))).toBeNull()
})

test('NC130.6: a first answer with no series says so in its place, and the temperature stays', async () => {
  await open('#/metrics/cpu', (r) =>
    r.series === 'cpu' ? history(r.series, r.range, []) : good(r),
  )
  expect(within(main()).queryByText(en('node-history-empty'))).not.toBeNull()
  expect(names().filter((n) => n !== undefined)).toEqual([
    en('metric-temperature'),
  ])
})

test('NC130.6: both answers with no series give the one sentence and no chart', async () => {
  await open('#/metrics/cpu', (r) => history(r.series, r.range, []))
  expect(within(main()).getAllByText(en('node-history-empty'))).toHaveLength(1)
  expect(main().querySelector('svg.node-history-plot, section svg')).toBeNull()
})

// ── .7 Units ────────────────────────────────────────────────────────────

test.each(['cpu', `gpu/${PCI}`])(
  'NC130.7: #/metrics/%s writes the use in whole per cent on an axis to one hundred',
  async (route) => {
    await open(`#/metrics/${route}`)
    expect(summary(use())).toBe(
      en('node-history-summary-cpu', '40', '10', '90'),
    )
    expect(axis(use())).toBe('100 %')
  },
)

test.each([
  ['ram', '65536 MiB'],
  [`vram/${PCI}`, '32624 MiB'],
])(
  "NC130.7: #/metrics/%s writes MiB on an axis to the live sample's total",
  async (route, top) => {
    await open(`#/metrics/${route}`)
    expect(summary(memory())).toBe(
      en('node-history-summary-mib', '3000', '1000', '6000'),
    )
    expect(axis(memory())).toBe(top)
  },
)

test('NC130.7: with the live sample unread, the memory axis tops at the highest max', async () => {
  await open('#/metrics/ram', good, { metrics: FAIL })
  expect(axis(memory())).toBe('6000 MiB')
})

test('NC130.7: a temperature is in whole degrees on an axis to 120 °C, its Figures in °C', async () => {
  await open('#/metrics/cpu')
  expect(summary(temperature())).toBe(
    en('node-history-summary-temp', '55', '40', '70'),
  )
  expect(axis(temperature())).toBe('120 °C')
  fireEvent.click(temperature().querySelector('summary')!)
  await settle()
  expect(
    [...temperature().querySelectorAll('th')].map((h) => h.textContent),
  ).toEqual([
    en('node-history-time'),
    en('node-history-min', '°C'),
    en('node-history-avg', '°C'),
    en('node-history-max', '°C'),
  ])
})

test('NC130.7: a value above the top is drawn at the top and written as it is', async () => {
  await open('#/metrics/cpu', (r) =>
    r.series === 'cpu-temp'
      ? history(r.series, r.range, [[130, 140, 150]])
      : good(r),
  )
  expect(summary(temperature())).toBe(
    en('node-history-summary-temp', '140', '130', '150'),
  )
  expect(axis(temperature())).toBe('120 °C')
  const drawn = [...temperature().querySelectorAll('path')]
  expect(drawn.length).toBeGreaterThan(0)
  for (const p of drawn) expect(p.getAttribute('d')).not.toContain('-')
})

// ── .8 Layout (the sheet's text) ────────────────────────────────────────

test.each(['100dvh', '8rem'])(
  "NC130.8: the sheet gives the window a min-height of %s (main's column, the plots' floor)",
  (value) => {
    const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
    expect(
      rulesOf(css).filter(
        (r) =>
          r.selector.includes('metric') &&
          declOf(r.body, 'min-height') === value,
      ),
    ).toHaveLength(1)
  },
)

test('131 design review: the live updates row wraps, its label beside the switch (sheet text)', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const last = (selector: string, prop: string) =>
    rulesOf(css)
      .filter((r) => r.selector === selector)
      .map((r) => declOf(r.body, prop))
      .filter((v) => v !== undefined)
      .at(-1)
  expect(last('.metric-bar > .check', 'flex-wrap')).toBe('wrap')
  expect(last('.metric-bar > .check > label', 'flex')).toBe('1 1 min-content')
})

// ── .9 Range change ─────────────────────────────────────────────────────

test('NC130.9: a range change reads both again without poll', async () => {
  const { reads } = await open('#/metrics/cpu')
  reads.length = 0
  await pick('24h')
  expect(queries(reads)).toEqual(pair('cpu', 'cpu-temp', '24h'))
})

test.each([
  ['cpu', 2],
  ['ram', 1],
])(
  'NC130.9: on #/metrics/%s the skeleton has one box per chart shown before: %i',
  async (route, boxes) => {
    const ctx = await open(`#/metrics/${route}`, (r) =>
      r.series === 'ram-temp' ? history(r.series, r.range, []) : good(r),
    )
    const held = deferred()
    ctx.answer = () => held.promise
    await pick('7d')
    expect(sections()).toEqual([])
    await tick(400)
    expect(main().querySelectorAll('.skeleton-box')).toHaveLength(boxes)
    expect(main().querySelector('.metric-charts .metric-charts')).toBeNull()
  },
)

test('NC130.9: a late answer of an earlier range is dropped', async () => {
  const ctx = await open('#/metrics/cpu')
  const slow = [deferred(), deferred()]
  let n = 0
  ctx.answer = (r) =>
    r.range === '4h'
      ? slow[n++]!.promise
      : history(r.series, r.range, [[700, 700, 700]])
  await pick('4h')
  await pick('24h')
  await act(async () => {
    slow[0]!.resolve(history('cpu', '4h'))
    slow[1]!.resolve(history('cpu-temp', '4h'))
  })
  await settle()
  expect(summary(use())).toBe(en('node-history-summary-cpu', '70', '70', '70'))
  expect(radio('24h').checked).toBe(true)
})

// ── .10 Live ────────────────────────────────────────────────────────────

test.each(Object.entries(STEPS))(
  'NC130.10: at %s both are read again with poll=1, %i s after the last answer',
  async (range, seconds) => {
    const { reads } = await open('#/metrics/cpu')
    if (range !== '1h') await pick(range)
    reads.length = 0
    await tick(seconds * 1000 - 1)
    expect(reads).toEqual([])
    await tick(1)
    expect(queries(reads)).toEqual(pair('cpu', 'cpu-temp', range, true))
  },
)

test('NC130.10: one pair at a time: the step counts from the last answer', async () => {
  const ctx = await open('#/metrics/cpu')
  const held = deferred()
  ctx.answer = (r) => (r.series === 'cpu' ? held.promise : good(r))
  ctx.reads.length = 0
  await tick(5000)
  await tick(10_000)
  expect(ctx.reads).toHaveLength(2)
  ctx.answer = good
  await act(async () => held.resolve(history('cpu', '1h')))
  await settle()
  await tick(4999)
  expect(ctx.reads).toHaveLength(2)
  await tick(1)
  expect(ctx.reads).toHaveLength(4)
})

test('NC130.10: a poll changes the charts and Updated in place: no skeleton, no announcement, no focus move', async () => {
  const ctx = await open('#/metrics/cpu')
  const chartBefore = use()
  const svg = chartBefore.querySelector('svg')
  const said = () =>
    within(main())
      .queryAllByRole('status')
      .map((s) => s.textContent)
  const before = said()
  radio('1h').focus()
  const held = deferred()
  ctx.answer = (r) => (r.series === 'cpu' ? held.promise : good(r))
  await tick(5000)
  await tick(400)
  expect(use()).toBe(chartBefore)
  expect(main().querySelector('.skeleton-box')).toBeNull()
  await act(async () => held.resolve(history('cpu', '1h', [[800, 800, 800]])))
  await settle()
  expect(use()).toBe(chartBefore)
  expect(use().querySelector('svg')).toBe(svg)
  expect(summary(use())).toBe(en('node-history-summary-cpu', '80', '80', '80'))
  expect(updatedLine().textContent).toBe(updated(NOW + 5400))
  expect(said()).toEqual(before)
  expect(document.activeElement).toBe(radio('1h'))
})

test('NC130.10: hidden, no read; visible again after a step, one read at once', async () => {
  const { reads } = await open('#/metrics/cpu')
  reads.length = 0
  showTab('hidden')
  await tick(60_000)
  expect(reads).toEqual([])
  showTab('visible')
  await settle()
  expect(queries(reads)).toEqual(pair('cpu', 'cpu-temp', '1h', true))
})

test('NC130.10: visible again before a step has passed, no read until it has', async () => {
  const { reads } = await open('#/metrics/cpu')
  reads.length = 0
  showTab('hidden')
  await tick(1000)
  showTab('visible')
  await settle()
  expect(reads).toEqual([])
  await tick(5000)
  expect(reads).toHaveLength(2)
})

test('NC130.10: Off stops the timer, On reads at once', async () => {
  const { reads } = await open('#/metrics/cpu')
  reads.length = 0
  await toggleLive()
  expect(live().checked).toBe(false)
  await tick(60_000)
  expect(reads).toEqual([])
  await toggleLive()
  expect(queries(reads)).toEqual(pair('cpu', 'cpu-temp', '1h', true))
})

test('NC130.10: with the switch Off a range change still reads, once', async () => {
  const { reads } = await open('#/metrics/cpu')
  await toggleLive()
  reads.length = 0
  await pick('4h')
  await tick(120_000)
  expect(queries(reads)).toEqual(pair('cpu', 'cpu-temp', '4h'))
})

test.each([
  ['the range changes', () => pick('24h')],
  ['Live updates is switched Off', () => toggleLive()],
])(
  'NC130.10: a poll in flight when %s does not paint when it arrives',
  async (_name, act_) => {
    const ctx = await open('#/metrics/cpu')
    const held = [deferred(), deferred()]
    let n = 0
    ctx.answer = () => held[n++]!.promise
    await tick(5000)
    expect(n).toBe(2)
    ctx.answer = good
    await act_()
    const shown = () => [
      summary(chart(en('node-gpu-use-label'))),
      updatedLine().textContent,
    ]
    const before = shown()
    await tick(1000)
    await act(async () => {
      held[0]!.resolve(history('cpu', '1h', [[800, 800, 800]]))
      held[1]!.resolve(history('cpu-temp', '1h'))
    })
    await settle()
    expect(shown()).toEqual(before)
  },
)

// ── .11 Figures ─────────────────────────────────────────────────────────

test('NC130.11: opening Figures turns Live updates Off and says so; closing it changes nothing', async () => {
  const { reads } = await open('#/metrics/cpu')
  const paused = () => within(main()).queryByText(en('metric-figures-paused'))
  expect(paused()).toBeNull()
  const figures = use().querySelector('summary')!
  fireEvent.click(figures)
  await settle()
  expect(live().checked).toBe(false)
  expect(paused()?.getAttribute('role')).toBe('status')
  expect(paused()?.classList.contains('visually-hidden')).toBe(true)
  reads.length = 0
  fireEvent.click(figures)
  await settle()
  await tick(60_000)
  expect(live().checked).toBe(false)
  expect(reads).toEqual([])
})

// ── .12 Failures ────────────────────────────────────────────────────────

test.each([
  ['a 502', FAIL, 'node-history-failed'],
  [
    'a network failure',
    () => Promise.reject(new TypeError('offline')),
    'node-history-failed',
  ],
  [
    'a body with no series',
    () => reply(200, { range: '1h' }),
    'node-history-failed',
  ],
  ['503 metrics-unavailable', DOWN, 'node-usage-unavailable'],
])(
  'NC130.12: %s at arrival says so with Read again, no alert, and no timer runs',
  async (_name, answer, key) => {
    const ctx = await open('#/metrics/cpu', answer)
    const words = within(main()).getByText(en(key))
    expect(words.closest('[role="alert"]')).toBeNull()
    expect(sections()).toEqual([])
    await tick(120_000)
    expect(ctx.reads).toHaveLength(2)
    ctx.answer = good
    fireEvent.click(readAgain())
    await settle()
    expect(queries(ctx.reads.slice(2))).toEqual(pair('cpu', 'cpu-temp', '1h'))
    expect(sections()).toHaveLength(2)
  },
)

test('NC130.12: a failure after a range change is an alert with Read again, and so after Read again', async () => {
  const ctx = await open('#/metrics/cpu')
  ctx.answer = FAIL
  await pick('7d')
  const alert = () => within(main()).getByRole('alert')
  expect(alert().textContent).toBe(en('node-history-failed'))
  fireEvent.click(readAgain())
  await settle()
  expect(alert().textContent).toBe(en('node-history-failed'))
  ctx.reads.length = 0
  await tick(3_600_000)
  expect(ctx.reads).toEqual([])
})

test.each([
  ['1h', 5],
  ['4h', 20],
  ['24h', 30],
])(
  'NC130.12: a failed timer read at %s keeps the charts and tries again after %i s',
  async (range, seconds) => {
    const ctx = await open('#/metrics/cpu')
    if (range !== '1h') await pick(range)
    expect(strip()).toBe('')
    ctx.answer = FAIL
    await tick(STEPS[range]! * 1000)
    expect(sections()).toHaveLength(2)
    ctx.reads.length = 0
    await tick(seconds * 1000 - 1)
    expect(ctx.reads).toEqual([])
    await tick(1)
    expect(ctx.reads).toHaveLength(2)
  },
)

test('NC130.12: the strip says since when, unchanged by later tries, and empties at the next good one', async () => {
  const ctx = await open('#/metrics/cpu')
  ctx.answer = (r) => (r.series === 'cpu' ? good(r) : FAIL())
  await tick(5000)
  const lost = en('metric-lost', clock(NOW))
  expect(strip()).toBe(lost)
  // 131 UL131.6: the icon is inside the status span, before the text.
  expect(
    main().querySelector(
      'div.logs-strip span[role="status"] > svg:first-child',
    ),
  ).not.toBeNull()
  expect(updatedLine().textContent).toBe(updated(NOW))
  await tick(5000)
  expect(strip()).toBe(lost)
  ctx.answer = good
  await tick(5000)
  expect(strip()).toBe('')
  expect(main().querySelector('div.logs-strip svg')).toBeNull()
  // 131 UL131.6: with no text the span is empty (`:has(> span:empty)`).
  expect(
    main().querySelector('div.logs-strip span[role="status"]')!.childNodes,
  ).toHaveLength(0)
})

// ── .13 The session ends ────────────────────────────────────────────────

const signInButton = () =>
  within(main()).getByRole('button', { name: en('session-sign-in') })

/** The window with its charts held, then a poll answered 401. */
async function ended() {
  const ctx = await open('#/metrics/cpu')
  ctx.answer = ENDED
  live().focus()
  await tick(5000)
  return ctx
}

test('NC130.13: a 401 keeps charts, range and switch, stops the timer and offers Sign in, the focus unmoved', async () => {
  const ctx = await ended()
  expect(sections()).toHaveLength(2)
  expect(radio('1h').checked).toBe(true)
  expect(live().checked).toBe(true)
  expect(strip()).toBe(en('metric-session-ended'))
  expect(signInButton().closest('.logs-strip')).not.toBeNull()
  expect(document.activeElement).toBe(live())
  ctx.reads.length = 0
  await tick(120_000)
  expect(ctx.reads).toEqual([])
})

test('NC130.13: after the sign-in the strip empties, both are read and the h1 has the focus', async () => {
  const ctx = await ended()
  ctx.answer = good
  ctx.reads.length = 0
  fireEvent.click(signInButton())
  await settle()
  signIn(screen.getByRole('dialog'))
  await settle()
  expect(strip()).toBe('')
  expect(ctx.reads.map((r) => r.series).sort()).toEqual(['cpu', 'cpu-temp'])
  expect(document.activeElement).toBe(h1())
})

test.each([
  ['focused', () => window.dispatchEvent(new Event('focus'))],
  ['visible', () => showTab('visible')],
])(
  'NC130.13: the window getting %s tries once; a 401 changes nothing, a good answer empties the strip',
  async (_name, happen) => {
    const ctx = await ended()
    ctx.reads.length = 0
    act(() => {
      happen()
    })
    await settle()
    expect(ctx.reads).toHaveLength(2)
    expect(strip()).toBe(en('metric-session-ended'))
    ctx.answer = good
    act(() => {
      happen()
    })
    await settle()
    expect(strip()).toBe('')
  },
)

test('NC130.13: a 401 to a range change keeps the window too, with Sign in', async () => {
  const ctx = await open('#/metrics/cpu')
  ctx.answer = ENDED
  await pick('7d')
  expect(strip()).toBe(en('metric-session-ended'))
  expect(radio('7d').checked).toBe(true)
  expect(signInButton()).toBeTruthy()
})

test.each([
  [401, 'session-required', 'signin-session-ended'],
  [403, 'session-not-administrator', 'session-revoked'],
])(
  'NC130.13: a %i at arrival shows the sign-in page',
  async (status, key, notice) => {
    await open('#/metrics/cpu', refusal(status, key))
    expect(within(main()).queryByText(en(notice))).not.toBeNull()
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
  },
)

test('NC130.13: a 403 to a poll shows the sign-in page, the charts gone', async () => {
  const ctx = await open('#/metrics/cpu')
  ctx.answer = refusal(403, 'session-not-administrator')
  await tick(5000)
  expect(within(main()).queryByText(en('session-revoked'))).not.toBeNull()
  expect(sections().filter((s) => s.querySelector('svg'))).toEqual([])
})
