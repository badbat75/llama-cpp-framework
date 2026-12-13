// Brief 70 (fe/briefs/70-node-metrics.md, part B, criteria MT.14 to MT.27): the
// node page's Usage history. A range picker (24 h by default), one chart per
// series of GET /api/node/metrics/history, read at arrival, at a range change
// and at Read again, never on a timer. The chart is a drawing hidden from the
// accessibility tree; its text (summary, Figures table) is the data. Geometry
// (MT.26), the stub states (MT.27), contrast and forced colours (MT.19's
// colours) belong to the UX check and are not pinned here.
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
import {
  GPUS,
  HISTORY,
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
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

const R9700 = 'AMD Radeon AI PRO R9700'
const IGPU = 'AMD Radeon Graphics'
const PCI = ['0000:03:00.0', '0000:07:00.0', '0000:80:00.0']
const T0 = Date.parse('2026-12-11T09:14:00Z') / 1000

const HOST = {
  ...NODE,
  gpus: [
    { ...GPUS[0]!, pci: PCI[0]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[1]!, name: R9700 },
    { ...GPUS[0]!, pci: PCI[2]!, name: IGPU },
  ],
}

type Pt = { t: number; min: number; avg: number; max: number } | null
const pt = (
  i: number,
  min: number,
  avg: number,
  max: number,
  step = 120,
): Pt => ({
  t: T0 + i * step,
  min,
  avg,
  max,
})
const body = (
  series: Array<{ name: string; points: Pt[] }>,
  step = 120,
  range = '24h',
) => ({ range, step, series })
const CPU3 = {
  name: 'cpu',
  // per mille: avg 200, 400, 600 -> mean 400 -> 40 %; min 100 -> 10 %; max 900 -> 90 %
  points: [pt(0, 100, 200, 300), pt(1, 300, 400, 500), pt(2, 500, 600, 900)],
}
const RAM3 = {
  name: 'ram',
  points: [pt(0, 1000, 2000, 3000), pt(1, 2000, 4000, 6000)],
}
const label = (n: number, name: string, pci: string) =>
  en('node-gpu-memory-host', String(n), name, pci)

function seq(...answers: Array<Record<string, unknown> | (() => unknown)>) {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    const v = typeof a === 'function' ? a() : a
    return v instanceof Response || v instanceof Promise ? v : reply(200, v)
  }
}
const DOWN = () => reply(503, { key: 'metrics-unavailable', args: [] })
const FAIL = () => reply(502, { key: 'client-other', args: [] })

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
async function settle(times = 1) {
  for (let i = 0; i < times; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}
async function open(options: BffOptions = {}) {
  const bff = fakeBff({
    node: HOST,
    devices: { probedAt: null, devices: [] },
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate('#/node')
  await settle(10)
  return { bff, main: screen.getByRole('main') }
}

const main = () => screen.getByRole('main')
const historyReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls
    .filter((c) => c.path.startsWith('/api/node/metrics/history'))
    .map((c) => c.path)
const h2 = (name: string) =>
  within(main()).queryByRole('heading', { level: 2, name })

/** The history section: what follows its h2 up to the next h2. */
function history(): HTMLElement[] {
  const head = h2(en('node-history-title'))
  expect(head, 'the h2 Usage history').not.toBeNull()
  const out: HTMLElement[] = []
  for (let el = head!.nextElementSibling; el; el = el.nextElementSibling) {
    if (el.tagName === 'H2') break
    out.push(el as HTMLElement)
  }
  return out
}
const inHistory = (sel: string): HTMLElement[] =>
  history().flatMap((el) => [
    ...(el.matches(sel) ? [el] : []),
    ...el.querySelectorAll<HTMLElement>(sel),
  ])
const charts = () => inHistory('section')
const chartNamed = (name: string): HTMLElement => {
  const c = charts().find((s) => s.querySelector('h3')?.textContent === name)
  expect(c, `the chart ${name}`).toBeDefined()
  return c!
}
const chartNames = () => charts().map((s) => s.querySelector('h3')?.textContent)
const radio = (name: string) =>
  within(main()).getByRole('radio', { name }) as HTMLInputElement
const pick = (range: string) =>
  fireEvent.click(radio(en(`node-history-range-${range}`)))
const readAgainButton = () =>
  within(main()).getAllByRole('button', { name: en('read-again') })[0]!
const summaryOf = (c: HTMLElement) =>
  c.querySelector('h3')!.nextElementSibling!.textContent
const shown = (sec: number) =>
  new Date(sec * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })

// ── MT.14: section and range picker ─────────────────────────────────────────

test('MT.14: an h2 Usage history after Usage and before the Hugging Face account', async () => {
  await open()
  const heads = [...main().querySelectorAll('h2')].map((h) => h.textContent)
  const usage = heads.indexOf(en('node-usage-title'))
  expect(usage).toBeGreaterThan(-1)
  // Brief 79 (NM.1) moved the GPUs section between Usage and the history, so
  // the history is no longer the heading right after Usage.
  expect(heads.indexOf(en('node-history-title'))).toBeGreaterThan(usage)
  expect(heads.indexOf(en('hf-title'))).toBeGreaterThan(usage + 1)
})

test('MT.14: the Radio group: a fieldset with the legend Range and five radios in order, 24 hours checked', async () => {
  await open()
  const set = inHistory('fieldset')[0]
  expect(set, 'a fieldset in the section').toBeDefined()
  expect(set!.querySelector('legend')?.textContent).toBe(
    en('node-history-range'),
  )
  const radios = [
    ...set!.querySelectorAll<HTMLInputElement>('input[type="radio"]'),
  ]
  expect(radios.map((r) => r.labels?.[0]?.textContent)).toEqual(
    ['1h', '4h', '24h', '7d', '30d'].map((r) => en(`node-history-range-${r}`)),
  )
  expect(radios.map((r) => r.checked)).toEqual([
    false,
    false,
    true,
    false,
    false,
  ])
  expect(new Set(radios.map((r) => r.name)).size, 'one group').toBe(1)
})

test.each([
  ['failed', { metricsHistory: FAIL }],
  ['empty', { metricsHistory: body([]) }],
  ['loading', { metricsHistory: () => new Promise(() => undefined) }],
] as const)(
  'MT.14: the picker shows whatever the read answered (%s)',
  async (_, options) => {
    await open(options as BffOptions)
    expect(inHistory('input[type="radio"]')).toHaveLength(5)
  },
)

// ── MT.15: reads ────────────────────────────────────────────────────────────

test('MT.15: arrival reads range=24h; a change of the checked radio reads that range; Read again reads the checked range', async () => {
  const { bff } = await open()
  expect(historyReads(bff)).toEqual(['/api/node/metrics/history?range=24h'])
  for (const r of ['1h', '4h', '7d', '30d']) {
    pick(r)
    await settle(3)
    expect(historyReads(bff).at(-1)).toBe(
      `/api/node/metrics/history?range=${r}`,
    )
  }
  expect(historyReads(bff)).toHaveLength(5)
  expect(radio(en('node-history-range-30d')).checked).toBe(true)
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(historyReads(bff)).toHaveLength(6)
  expect(historyReads(bff).at(-1)).toBe('/api/node/metrics/history?range=30d')
})

test('MT.15: never on a timer: 60 s idle send no history read', async () => {
  const { bff } = await open()
  const before = historyReads(bff).length
  await step(60_000)
  expect(historyReads(bff)).toHaveLength(before)
})

test('MT.15: the answer of an earlier read is dropped when a later one was sent', async () => {
  const slow = deferred()
  let n = 0
  const { bff } = await open({
    metricsHistory: () =>
      ++n === 1
        ? reply(200, body([CPU3]))
        : n === 2
          ? slow.promise
          : reply(200, body([RAM3], 20, '4h')),
  })
  pick('7d')
  await settle(2)
  pick('4h')
  await settle(5)
  expect(chartNames()).toEqual([en('node-usage-ram')])
  await act(async () => {
    slow.resolve(reply(200, body([CPU3], 900, '7d')))
  })
  await settle(5)
  expect(chartNames(), 'the late 7 d answer is dropped').toEqual([
    en('node-usage-ram'),
  ])
  expect(historyReads(bff)).toHaveLength(3)
})

test('MT.15: an answer that lands after the page was left is dropped (no read of it shown later)', async () => {
  const slow = deferred()
  await open({ metricsHistory: () => slow.promise })
  navigate('#/')
  await settle(5)
  await act(async () => {
    slow.resolve(reply(200, body([CPU3])))
  })
  await settle(3)
  expect(document.querySelector('.memory-row')).toBeNull()
})

// ── MT.16: loading ──────────────────────────────────────────────────────────

test('MT.16: while a read is open the charts are gone, a status says Reading the history at once, and two skeleton boxes follow after 300 ms at arrival', async () => {
  await open({ metricsHistory: () => new Promise(() => undefined) })
  expect(charts()).toHaveLength(0)
  const status = inHistory('[role="status"]').find(
    (e) => e.textContent === en('node-history-loading'),
  )
  expect(status, 'the polite status').toBeDefined()
  expect(inHistory('.skeleton-box'), 'not at once').toHaveLength(0)
  await step(500)
  expect(inHistory('.skeleton-box')).toHaveLength(2)
})

test('MT.16: a later read shows one skeleton box per series of the last answer, after 300 ms', async () => {
  const gate = deferred()
  let n = 0
  await open({
    metricsHistory: () =>
      ++n === 1
        ? reply(
            200,
            body([
              CPU3,
              RAM3,
              { name: 'vram:' + PCI[0], points: [pt(0, 1, 2, 3)] },
            ]),
          )
        : gate.promise,
  })
  expect(charts()).toHaveLength(3)
  pick('7d')
  await settle(2)
  expect(charts()).toHaveLength(0)
  expect(inHistory('.skeleton-box')).toHaveLength(0)
  await step(500)
  expect(inHistory('.skeleton-box')).toHaveLength(3)
  expect(
    inHistory('[role="status"]').some(
      (e) => e.textContent === en('node-history-loading'),
    ),
  ).toBe(true)
})

test('MT.16: the page skeleton does not wait for the history read', async () => {
  await open({ metricsHistory: () => new Promise(() => undefined) })
  expect(within(main()).queryByText(en('node-loading'))).toBeNull()
  expect(h2(en('node-history-title'))).not.toBeNull()
})

// ── MT.17: which charts ─────────────────────────────────────────────────────

test('MT.17: one chart per cpu, ram and vram series in the answer order, headed by the label of MT.6; other names are left out', async () => {
  await open({
    metricsHistory: body([
      { name: 'vram:' + PCI[1], points: [pt(0, 1, 2, 3)] },
      CPU3,
      { name: 'swap', points: [pt(0, 1, 2, 3)] },
      RAM3,
      { name: 'vram:0000:99:00.0', points: [pt(0, 1, 2, 3)] },
    ]),
  })
  expect(chartNames()).toEqual([
    label(2, R9700, PCI[1]!),
    en('node-usage-cpu'),
    en('node-usage-ram'),
    en('node-usage-gpu-pci', '0000:99:00.0'),
  ])
  for (const c of charts()) expect(c.querySelector('h3')).not.toBeNull()
})

// ── MT.18: axes ─────────────────────────────────────────────────────────────

test('MT.18: the CPU axis runs 0 to 100 %, the labels are text inside the aria-hidden block', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chartNamed(en('node-usage-cpu'))
  const hidden = c.querySelector('[aria-hidden="true"]')!
  expect(hidden.textContent).toContain('100 %')
  expect(hidden.textContent).toContain('0')
})

test('MT.18: the memory axis tops at the total of the latest live sample: RAM 65536 MiB, a card its totalMib', async () => {
  await open({
    metricsHistory: body([
      RAM3,
      { name: 'vram:' + PCI[2], points: [pt(0, 1, 2, 3)] },
    ]),
  })
  expect(
    chartNamed(en('node-usage-ram')).querySelector('[aria-hidden="true"]')!
      .textContent,
  ).toContain('65536 MiB')
  expect(
    chartNamed(label(3, IGPU, PCI[2]!)).querySelector('[aria-hidden="true"]')!
      .textContent,
  ).toContain('2048 MiB')
})

test('MT.18: with no live total the axis tops at the highest max of the range, and at 1 when that is 0', async () => {
  await open({
    metrics: { ...METRICS, ram: null, ramReason: 'ram-read-failed' },
    metricsHistory: body([RAM3]),
  })
  expect(
    chartNamed(en('node-usage-ram')).querySelector('[aria-hidden="true"]')!
      .textContent,
  ).toContain('6000 MiB')
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({
    metrics: { ...METRICS, ram: null, ramReason: 'ram-read-failed' },
    metricsHistory: body([{ name: 'ram', points: [pt(0, 0, 0, 0)] }]),
  })
  expect(
    chartNamed(en('node-usage-ram')).querySelector('[aria-hidden="true"]')!
      .textContent,
  ).toContain('1 MiB')
})

test('MT.18: under the plot the range start (first t) and end (last t + step) are time elements with the UTC ISO moment', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const times = [
    ...chartNamed(en('node-usage-cpu')).querySelectorAll<HTMLTimeElement>(
      '[aria-hidden="true"] time',
    ),
  ]
  expect(times.map((t) => t.dateTime)).toEqual([
    new Date(T0 * 1000).toISOString(),
    new Date((T0 + 3 * 120) * 1000).toISOString(),
  ])
  expect(times.map((t) => t.textContent)).toEqual([
    shown(T0),
    shown(T0 + 3 * 120),
  ])
})

// ── MT.19: the drawing ──────────────────────────────────────────────────────

test('MT.19: an inline svg, aria-hidden, viewBox 0 0 <points> 100, preserveAspectRatio none, non-scaling strokes', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const svg = chartNamed(en('node-usage-cpu')).querySelector('svg')!
  expect(svg).not.toBeNull()
  expect(
    svg.closest('[aria-hidden="true"]') ?? svg.getAttribute('aria-hidden'),
  ).toBeTruthy()
  expect(svg.getAttribute('viewBox')).toBe('0 0 3 100')
  expect(svg.getAttribute('preserveAspectRatio')).toBe('none')
  const paths = [...svg.querySelectorAll('path, line, polyline')]
  expect(paths.length).toBeGreaterThanOrEqual(3)
  for (const p of paths)
    expect(p.getAttribute('vector-effect'), p.outerHTML).toBe(
      'non-scaling-stroke',
    )
})

test('MT.19: a gap is drawn as nothing: a run of points on each side of it is its own set of paths', async () => {
  const run = (n: number): Pt[] =>
    Array.from({ length: n }, (_, i) => pt(i, 100, 200, 300))
  await open({ metricsHistory: body([{ name: 'cpu', points: run(4) }]) })
  const whole = chartNamed(en('node-usage-cpu')).querySelectorAll(
    'svg path',
  ).length
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  const gap = run(4)
  gap[2] = null
  await open({ metricsHistory: body([{ name: 'cpu', points: gap }]) })
  const split = chartNamed(en('node-usage-cpu')).querySelectorAll(
    'svg path',
  ).length
  expect(whole).toBeGreaterThan(0)
  expect(split, 'two runs draw twice the paths of one').toBeGreaterThan(whole)
})

// ── MT.20: the summary ──────────────────────────────────────────────────────

test('MT.20: the CPU summary is the mean avg, lowest min and highest max in whole per cent, gaps left out', async () => {
  await open({
    metricsHistory: body([
      {
        name: 'cpu',
        points: [CPU3.points[0]!, null, CPU3.points[1]!, CPU3.points[2]!],
      },
    ]),
  })
  expect(summaryOf(chartNamed(en('node-usage-cpu')))).toBe(
    en('node-history-summary-cpu', '40', '10', '90'),
  )
})

test('MT.20: the memory summary is in whole MiB', async () => {
  await open({
    metricsHistory: body([
      {
        name: 'ram',
        points: [pt(0, 1000.4, 2000, 3000), pt(1, 2000, 4001, 6000.6)],
      },
    ]),
  })
  expect(summaryOf(chartNamed(en('node-usage-ram')))).toBe(
    en('node-history-summary-mib', '3001', '1000', '6001'),
  )
})

test('MT.20: a series with no non-null point says no samples, muted, with no drawing and no Figures', async () => {
  await open({ metricsHistory: body([{ name: 'cpu', points: [null, null] }]) })
  const c = chartNamed(en('node-usage-cpu'))
  expect(c.querySelector('p.muted')?.textContent).toBe(
    en('node-history-no-samples'),
  )
  expect(c.querySelector('svg')).toBeNull()
  expect(c.querySelector('details')).toBeNull()
})

// ── MT.21: Figures ──────────────────────────────────────────────────────────

const figures = (c: HTMLElement) => c.querySelector('details')!

test('MT.21: Figures is a native details, closed by default, its summary named Figures plus the chart h3, its table not rendered while closed', async () => {
  await open({ metricsHistory: body([CPU3, RAM3]) })
  const c = chartNamed(en('node-usage-cpu'))
  const d = figures(c)
  expect(d).not.toBeNull()
  expect(d.open).toBe(false)
  expect(d.querySelector('table')).toBeNull()
  const s = d.querySelector('summary')!
  expect(s.textContent).toContain(en('node-history-figures'))
  expect(s.textContent).toContain(en('node-usage-cpu'))
  const names = charts().map(
    (x) => figures(x).querySelector('summary')!.textContent,
  )
  expect(new Set(names).size, 'summaries differ').toBe(2)
  expect(s.querySelector('span')?.textContent).toBe(en('node-usage-cpu'))
})

test('MT.21: opened, the table has the four columns with the unit, one row per point, oldest first, figures rounded as the summary', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chartNamed(en('node-usage-cpu'))
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const table = c.querySelector('table')!
  expect(table).not.toBeNull()
  expect([...table.querySelectorAll('th')].map((h) => h.textContent)).toEqual([
    en('node-history-time'),
    en('node-history-min', '%'),
    en('node-history-avg', '%'),
    en('node-history-max', '%'),
  ])
  const rows = [...table.querySelectorAll('tbody tr')].map((r) =>
    [...r.querySelectorAll('td')].slice(1).map((d) => d.textContent),
  )
  expect(rows).toEqual([
    ['10', '20', '30'],
    ['30', '40', '50'],
    ['50', '60', '90'],
  ])
  const t = table.querySelector('tbody tr time') as HTMLTimeElement
  expect(t.dateTime).toBe(new Date(T0 * 1000).toISOString())
  expect(table.getAttribute('aria-labelledby')).toBe(c.querySelector('h3')!.id)
  expect(c.querySelector('h3')!.id).not.toBe('')
})

test('MT.21: the time is medium date and medium time for 1 h and 4 h, short time for the rest', async () => {
  const at = (range: string) => async () => {
    await open({ metricsHistory: body([CPU3], 5, range) })
    const c = chartNamed(en('node-usage-cpu'))
    fireEvent.click(figures(c).querySelector('summary')!)
    await settle(2)
    return c.querySelector('tbody tr time')!.textContent
  }
  const long = (s: number, ts: 'medium' | 'short') =>
    new Date(s * 1000).toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: ts,
    })
  expect(await at('1h')()).toBe(long(T0, 'medium'))
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  expect(await at('7d')()).toBe(long(T0, 'short'))
})

test('MT.21: a run of null points is one row: its first t, one cell spanning the three, No sample until the run end', async () => {
  await open({
    metricsHistory: body([
      {
        name: 'cpu',
        points: [pt(0, 100, 200, 300), null, null, pt(3, 100, 200, 300)],
      },
    ]),
  })
  const c = chartNamed(en('node-usage-cpu'))
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const rows = [...c.querySelectorAll('tbody tr')]
  expect(rows).toHaveLength(3)
  const gap = rows[1]!
  expect(gap.querySelectorAll('td')).toHaveLength(2)
  expect(gap.querySelectorAll('td')[1]!.getAttribute('colspan')).toBe('3')
  expect((gap.querySelector('td time') as HTMLTimeElement).dateTime).toBe(
    new Date((T0 + 120) * 1000).toISOString(),
  )
  const end = gap
    .querySelectorAll('td')[1]!
    .querySelector('time') as HTMLTimeElement
  expect(end.dateTime).toBe(new Date((T0 + 3 * 120) * 1000).toISOString())
  expect(gap.querySelectorAll('td')[1]!.textContent).toContain(
    en('node-history-gap', end.textContent ?? ''),
  )
})

test('MT.21: the table sits in a div.table-scroll that is a focusable region named by the h3', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chartNamed(en('node-usage-cpu'))
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const box = c.querySelector('div.table-scroll')!
  expect(box.contains(c.querySelector('table'))).toBe(true)
  expect(box.getAttribute('tabindex')).toBe('0')
  expect(box.getAttribute('role')).toBe('region')
  expect(box.getAttribute('aria-labelledby')).toBe(c.querySelector('h3')!.id)
})

// ── MT.22 to MT.24: empty, failed, unavailable ──────────────────────────────

test('MT.22: an answer with no series of the three kinds shows the empty sentence under the picker and no chart', async () => {
  await open({
    metricsHistory: body([{ name: 'swap', points: [pt(0, 1, 2, 3)] }]),
  })
  expect(charts()).toHaveLength(0)
  expect(
    inHistory('p').some((p) => p.textContent === en('node-history-empty')),
  ).toBe(true)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({ metricsHistory: body([]) })
  expect(
    inHistory('p').some((p) => p.textContent === en('node-history-empty')),
  ).toBe(true)
})

test('MT.23: a failed read at arrival is a paragraph, not an alert, with a Read again that re-reads the history only', async () => {
  const { bff } = await open({ metricsHistory: seq(FAIL, body([CPU3])) })
  const p = inHistory('p').find(
    (e) => e.textContent === en('node-history-failed'),
  )
  expect(p).toBeDefined()
  expect(p!.getAttribute('role')).not.toBe('alert')
  expect(inHistory('[role="alert"]')).toHaveLength(0)
  const again = within(
    history().find((e) => e.querySelector('button') || e.matches('button'))!,
  ).getAllByRole('button', { name: en('read-again') })[0]!
  const nodes = bff.to('GET', '/api/node').length
  const metrics = bff.to('GET', '/api/node/metrics').length
  fireEvent.click(again)
  await settle(5)
  expect(historyReads(bff)).toHaveLength(2)
  expect(bff.to('GET', '/api/node')).toHaveLength(nodes)
  expect(bff.to('GET', '/api/node/metrics')).toHaveLength(metrics)
  expect(chartNames()).toEqual([en('node-usage-cpu')])
})

test('MT.23: a failure after a range change is a role=alert paragraph, and so after the section Read again', async () => {
  await open({ metricsHistory: seq(body([CPU3]), FAIL, FAIL) })
  pick('7d')
  await settle(5)
  const alert = inHistory('[role="alert"]')
  expect(alert.map((a) => a.textContent)).toContain(en('node-history-failed'))
  expect(radio(en('node-history-range-7d')).checked).toBe(true)
  const again = within(
    history().find((e) => e.querySelector('button') || e.matches('button'))!,
  ).getAllByRole('button', { name: en('read-again') })[0]!
  fireEvent.click(again)
  await settle(5)
  expect(inHistory('[role="alert"]').map((a) => a.textContent)).toContain(
    en('node-history-failed'),
  )
})

test('MT.23: a malformed history body (no series, no step) is failed', async () => {
  await open({ metricsHistory: { range: '24h' } })
  expect(
    inHistory('p').some((p) => p.textContent === en('node-history-failed')),
  ).toBe(true)
})

test('MT.24: unavailable leaves the whole section out, the h2 included', async () => {
  await open({ metricsHistory: DOWN })
  expect(h2(en('node-history-title'))).toBeNull()
  expect(within(main()).queryByRole('radio')).toBeNull()
})

test('MT.24: a later Read again whose history answers brings the section back with the checked range kept', async () => {
  const { bff } = await open({
    metricsHistory: seq(body([CPU3]), DOWN, body([CPU3], 900, '7d')),
  })
  pick('7d')
  await settle(5)
  expect(h2(en('node-history-title'))).toBeNull()
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(h2(en('node-history-title'))).not.toBeNull()
  expect(radio(en('node-history-range-7d')).checked).toBe(true)
  expect(historyReads(bff).at(-1)).toBe('/api/node/metrics/history?range=7d')
  expect(charts()).toHaveLength(1)
})

test('MT.24: when the focus was in the section as it goes, it moves to the page h1', async () => {
  await open({ metricsHistory: seq(body([CPU3]), DOWN) })
  const r = radio(en('node-history-range-7d'))
  r.focus()
  pick('7d')
  await settle(5)
  expect(h2(en('node-history-title'))).toBeNull()
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

test('MT.24: a history that goes unavailable while the focus is elsewhere moves no focus', async () => {
  await open({ metricsHistory: seq(body([CPU3]), DOWN) })
  const sw = within(main()).getByRole('switch')
  sw.focus()
  fireEvent.click(readAgainButton())
  await settle(5)
  expect(h2(en('node-history-title'))).toBeNull()
  expect(document.activeElement).not.toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

// ── MT.25: session ──────────────────────────────────────────────────────────

test.each([
  [401, 'session-required', 'signin-session-ended'],
  [403, 'session-not-administrator', 'session-revoked'],
] as const)(
  'MT.25: a %i answer to the history signs out, at arrival and at a range change',
  async (status, key, notice) => {
    const out = () => reply(status, { key, args: [] })
    await open({ metricsHistory: out })
    await settle(5)
    expect(within(main()).queryByText(en(notice))).not.toBeNull()
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
    cleanup()
    vi.useRealTimers()
    startAt('#/')
    await open({ metricsHistory: seq(body([CPU3]), out) })
    pick('4h')
    await settle(5)
    expect(within(main()).queryByText(en(notice))).not.toBeNull()
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
  },
)

// ── MT.13 (history part) and MT.6: copy, tab order, names ───────────────────

test('MT.13: Copy this page copies nothing of the history, and the section is data-copy skip', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  await open({ metricsHistory: body([CPU3]) })
  fireEvent.click(within(main()).getByRole('button', { name: en('page-copy') }))
  await settle(3)
  const text = writeText.mock.calls[0]![0]
  for (const k of [
    'node-history-title',
    'node-history-range',
    'node-history-range-24h',
    'node-history-figures',
  ])
    expect(text, k).not.toContain(en(k))
  expect(text).not.toContain('Average 40 %')
  expect(
    history().every(
      (e) =>
        e.closest('[data-copy="skip"]') !== null ||
        e.getAttribute('data-copy') === 'skip',
    ),
    'every element of the section is skipped',
  ).toBe(true)
})

test('MT.13: the tab order is the switch, one stop for the range radios, then each chart Figures summary in chart order, then the Hugging Face controls', async () => {
  await open({ metricsHistory: body([CPU3, RAM3]) })
  const tabbable = [
    ...main().querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), summary, [tabindex="0"]',
    ),
  ].filter(
    (el) =>
      !(el instanceof HTMLInputElement && el.type === 'radio' && !el.checked),
  )
  const at = (el: Element) => tabbable.indexOf(el as HTMLElement)
  const sw = within(main()).getByRole('switch')
  const checked = radio(en('node-history-range-24h'))
  const sums = charts().map((c) => c.querySelector('summary')!)
  expect(at(sw)).toBeLessThan(at(checked))
  expect(at(checked)).toBeLessThan(at(sums[0]!))
  expect(at(sums[0]!)).toBeLessThan(at(sums[1]!))
  const hf = within(main()).getByRole('heading', { name: en('hf-title') })
  const after = tabbable.filter(
    (el) => hf.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
  )
  if (after.length > 0) expect(at(sums[1]!)).toBeLessThan(at(after[0]!))
})

test('MT.14: the drawing hides from the accessibility tree: no chart text outside the h3, the summary, Figures and the aria-hidden block is exposed as data', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chartNamed(en('node-usage-cpu'))
  const exposed = [...c.children].filter(
    (e) => e.getAttribute('aria-hidden') !== 'true',
  )
  expect(exposed.map((e) => e.tagName)).toEqual(['H3', 'P', 'DETAILS'])
  expect(c.querySelectorAll('svg')).toHaveLength(1)
  expect(
    c.querySelector('svg')!.closest('[aria-hidden="true"]') ??
      c.querySelector('svg[aria-hidden="true"]'),
  ).not.toBeNull()
})

test('MT.17: the default HISTORY fixture draws five charts, three of them named as the GPUs below', async () => {
  await open({ metricsHistory: HISTORY })
  expect(chartNames()).toEqual([
    en('node-usage-cpu'),
    en('node-usage-ram'),
    label(1, R9700, PCI[0]!),
    label(2, R9700, PCI[1]!),
    label(3, IGPU, PCI[2]!),
  ])
})

// ── M6B1 review: the section's Read again keeps the focus in the section ────
// The `failed` Read again unmounts when its read starts (the loading view has
// none). Decision: the focus moves to the section's h2 (tabindex -1) as the
// read starts; a 503 then moves it on to the page h1 (MT.24).

async function pressSectionReadAgain() {
  const btn = within(
    history().find((e) => e.querySelector('button') || e.matches('button'))!,
  ).getAllByRole('button', { name: en('read-again') })[0]!
  btn.focus()
  expect(document.activeElement).toBe(btn)
  fireEvent.click(btn)
  await settle(5)
}
const sectionH2 = () => h2(en('node-history-title'))

test('MT.24: Read again pressed in the failed section, answered unavailable, leaves the focus on the page h1 (M6B1 review)', async () => {
  await open({ metricsHistory: seq(FAIL, DOWN) })
  await pressSectionReadAgain()
  expect(sectionH2()).toBeNull()
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

test('MT.23: Read again pressed in the failed section, answered ok, leaves the focus on the section h2 (M6B1 review)', async () => {
  await open({ metricsHistory: seq(FAIL, body([CPU3])) })
  await pressSectionReadAgain()
  expect(chartNames()).toEqual([en('node-usage-cpu')])
  expect(document.activeElement).toBe(sectionH2())
  expect(sectionH2()!.getAttribute('tabindex')).toBe('-1')
})

test('MT.23: Read again pressed in the failed section, answered failed, keeps the focus on the h2 and shows the alert (M6B1 review)', async () => {
  await open({ metricsHistory: seq(FAIL, FAIL) })
  await pressSectionReadAgain()
  expect(inHistory('[role="alert"]').map((a) => a.textContent)).toContain(
    en('node-history-failed'),
  )
  expect(document.activeElement).toBe(sectionH2())
})

test('MT.25: a 401 answering the section Read again signs out, as at arrival (M6B1 review)', async () => {
  await open({
    metricsHistory: seq(FAIL, () =>
      reply(401, { key: 'session-required', args: [] }),
    ),
  })
  await pressSectionReadAgain()
  expect(within(main()).queryByText(en('signin-session-ended'))).not.toBeNull()
  expect(document.querySelector('input[type="password"]')).not.toBeNull()
})

test('MT.16: a second read sent before 300 ms restarts the skeleton timer (M6B1 review)', async () => {
  let n = 0
  await open({
    metricsHistory: () =>
      ++n === 1 ? FAIL() : new Promise<Response>(() => undefined),
  })
  fireEvent.click(
    within(
      history().find((e) => e.querySelector('button') || e.matches('button'))!,
    ).getAllByRole('button', { name: en('read-again') })[0]!,
  )
  await step(200)
  expect(inHistory('.skeleton-box')).toHaveLength(0)
  pick('7d')
  await step(200)
  // 400 ms since the first read, 200 ms since the second
  expect(inHistory('.skeleton-box'), 'timer restarted').toHaveLength(0)
  await step(150)
  expect(inHistory('.skeleton-box').length).toBeGreaterThan(0)
})

// ── History review (coordinator, 2026-12-12) ────────────────────────────────

test('MT.21 (history review D1): clicking the Figures summary opens the details and renders the table, a second click closes it and the table is gone', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const d = figures(chartNamed(en('node-usage-cpu')))
  const summary = d.querySelector('summary')!
  fireEvent.click(summary)
  await settle(2)
  expect(d.open, 'open after the first click').toBe(true)
  expect(d.querySelector('table'), 'the table after the first click').not.toBe(
    null,
  )
  fireEvent.click(summary)
  await settle(2)
  expect(d.open, 'closed after the second click').toBe(false)
  expect(d.querySelector('table'), 'no table after the second').toBeNull()
})

test('MT.21 (history review D1): a details opened natively (open set, then its toggle event, as a keyboard activation does) renders the table', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const d = figures(chartNamed(en('node-usage-cpu')))
  await act(async () => {
    d.open = true
    d.dispatchEvent(new Event('toggle'))
  })
  await settle(2)
  expect(d.open).toBe(true)
  expect(d.querySelector('table'), 'the table after a native open').not.toBe(
    null,
  )
})

test('MT.19 (history review D2): under forced colours the band has no fill (fill: none), not Canvas', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const blocks = [...css.matchAll(/@media \(forced-colors: active\) \{/g)]
  const rules: string[] = []
  for (const m of blocks) {
    let depth = 1
    let i = m.index! + m[0].length
    const start = i
    for (; i < css.length && depth > 0; i++) {
      if (css[i] === '{') depth++
      else if (css[i] === '}') depth--
    }
    const block = css.slice(start, i - 1)
    for (const r of block.matchAll(/\.node-history-band\s*\{([^}]*)\}/g))
      rules.push(r[1]!)
  }
  expect(rules.length, 'a forced-colours rule for the band').toBe(1)
  expect(rules[0]).toMatch(/fill:\s*none/)
})

// The cascade winner of every forced-colours rule against the base rules of
// the same element (same last compound, same property): equal specificity is
// won by the later rule, and a @media adds none, so a forced rule written
// before its base is dead. Specificity counts ids, then classes, attributes
// and pseudo-classes, then types and pseudo-elements.
function specificity(selector: string): number[] {
  const s = selector.replace(/\[[^\]]*\]/g, '[a]')
  const ids = (s.match(/#[\w-]+/g) ?? []).length
  const classes =
    (s.match(/\.[\w-]+/g) ?? []).length +
    (s.match(/\[a\]/g) ?? []).length +
    (s.match(/(?<!:):(?!:)[\w-]+/g) ?? []).length
  const types =
    (s.match(/::[\w-]+/g) ?? []).length +
    (s.match(/(?:^|[\s>+~])[a-z][\w-]*/gi) ?? []).length
  return [ids, classes, types]
}

function beats(a: number[], b: number[]): number {
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i]! - b[i]!
  return 0
}

type Rule = { selector: string; props: string[]; at: number; forced: boolean }

function sheetRules(css: string): Rule[] {
  const out: Rule[] = []
  const walk = (from: number, to: number, forced: boolean, top: boolean) => {
    let i = from
    while (i < to) {
      const open = css.indexOf('{', i)
      if (open < 0 || open >= to) return
      let depth = 1
      let j = open + 1
      for (; j < to && depth > 0; j++) {
        if (css[j] === '{') depth++
        else if (css[j] === '}') depth--
      }
      const head = css.slice(i, open).trim()
      if (head.startsWith('@')) {
        if (/^@media \(forced-colors: active\)/.test(head))
          walk(open + 1, j - 1, true, false)
      } else if (forced || top) {
        const props = [...css.slice(open + 1, j - 1).matchAll(/([\w-]+)\s*:/g)]
          .map((m) => m[1]!)
          .filter((p) => !p.startsWith('--'))
        for (const sel of head.split(',')) {
          out.push({ selector: sel.trim(), props, at: i, forced })
        }
      }
      i = j
    }
  }
  walk(0, css.length, false, true)
  return out
}

const lastCompound = (sel: string) =>
  sel
    .trim()
    .split(/[\s>+~]+/)
    .pop()!

test('MT.19 (history review D4): every forced-colours rule wins the cascade over the base rules of its element', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = sheetRules(css)
  const forced = rules.filter((r) => r.forced)
  expect(forced.length, 'forced-colours rules were read').toBeGreaterThan(3)
  const lost: string[] = []
  for (const f of forced) {
    for (const b of rules.filter(
      (r) =>
        !r.forced &&
        lastCompound(r.selector) === lastCompound(f.selector) &&
        r.props.some((p) => f.props.includes(p)),
    )) {
      const d = beats(specificity(f.selector), specificity(b.selector))
      if (d < 0 || (d === 0 && f.at < b.at))
        lost.push(`${f.selector} loses to ${b.selector}`)
    }
  }
  expect(lost).toEqual([])
})

test('MT.18, MT.21 (history review D3): an answer whose range is none of the five uses the answer step for the end time and the gap end, not the picker step', async () => {
  const odd = 777
  await open({
    metricsHistory: body(
      [
        {
          name: 'cpu',
          points: [pt(0, 100, 200, 300, odd), null, pt(2, 100, 200, 300, odd)],
        },
      ],
      odd,
      '99x',
    ),
  })
  const c = chartNamed(en('node-usage-cpu'))
  const times = [...c.querySelectorAll<HTMLTimeElement>('time')]
  expect(times[1]!.dateTime, 'the plot end is last t + the answer step').toBe(
    new Date((T0 + 2 * odd + odd) * 1000).toISOString(),
  )
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const gap = c.querySelectorAll('tbody tr')[1]!
  const end = gap.querySelectorAll('td')[1]!.querySelector('time')!
  expect(end.dateTime, 'the gap end is the next point t').toBe(
    new Date((T0 + 2 * odd) * 1000).toISOString(),
  )
})

// ── The design review of 2026-12-12 (r717074): MT.18, MT.19, MT.21 ────────

const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** The declarations of the sheet's rules whose selector list holds `selector`. */
function declsOf(selector: string): string {
  const out: string[] = []
  for (const m of SHEET.matchAll(/(?<=^|[};])\s*([^{}@;]+)\{([^{}]*)\}/g)) {
    const sels = m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' '))
    if (sels.includes(selector)) out.push(m[2]!)
  }
  return out.join('\n')
}
const declared = (body: string, name: string, value: string) =>
  new RegExp(`(^|[;\\s])${name}\\s*:\\s*${value}\\s*(;|$)`).test(body)

test('MT.19 (history review D1): a CPU point of 110 per mille draws its average at y 89, not at the top', async () => {
  await open({
    metricsHistory: body([
      { name: 'cpu', points: [pt(0, 50, 110, 200), pt(1, 50, 110, 200)] },
    ]),
  })
  const c = chartNamed(en('node-usage-cpu'))
  const d = c.querySelector('.node-history-avg')!.getAttribute('d')!
  expect(d).toMatch(/^M 0 /)
  expect(Number(d.split(' ')[2]), 'the first y').toBeCloseTo(89, 1)
})

test('MT.18 (history review D2): the axis labels stand beside the plot: .node-history-plot is a grid of a label column and the svg column', () => {
  const plot = declsOf('.node-history-plot')
  expect(declared(plot, 'display', 'grid')).toBe(true)
  // NH70c amended this: the label column is no longer plain `auto` (the top
  // label's width pushed each svg right by a different amount); the shared
  // width is pinned in the NH70c test below, on the same rule.
  expect(plot).toMatch(/grid-template-columns\s*:/)
  const svg = declsOf('.node-history-plot > svg')
  expect(svg, 'the svg is in column 2').toMatch(
    /grid-(area|column)\s*:\s*(1\s*\/\s*2|2)/,
  )
  const labels = declsOf('.node-history-axis-top')
  expect(labels, 'the labels are in column 1').toMatch(
    /grid-(area|column)\s*:\s*(\d+\s*\/\s*1|1)/,
  )
})

test('MT.21 (history review, user 2026-12-12): the open Figures table scrolls in a box capped at 20rem and does not break words anywhere', () => {
  const box = declsOf('.node-history-figures .table-scroll')
  expect(declared(box, 'max-height', '20rem')).toBe(true)
  expect(declared(box, 'overflow-y', 'auto')).toBe(true)
  expect(
    declared(declsOf('.node-history-table'), 'overflow-wrap', 'normal'),
  ).toBe(true)
})

// ── NH70c: the plot's grid holds its times (brief 70 MT.18, the designer's
// finding of 2026-12-12) ──────────────────────────────────────────────────────
// The label column was `auto`, so each chart's svg was pushed right by its own
// top label's width (about 40 px for "100 %", 68 px for "65536 MiB") and the
// side-by-side plots started at different x; the times row stood outside the
// plot at the full chart width, so the range's start sat under the labels, not
// under the first point. The fix: the times row moves inside .node-history-plot
// at row 3, column 2, and the label column takes one shared width for every
// chart (the designer proposes minmax(4.5rem, auto); any single value that is
// not plain auto answers).

/** The tracks of a grid-template-columns value: the whitespace between tracks
 * splits, the whitespace inside a function (minmax(4.5rem, auto)) does not. */
function tracks(value: string): string[] {
  const out: string[] = []
  let depth = 0
  let cur = ''
  for (const ch of value) {
    if (ch === '(') depth += 1
    else if (ch === ')') depth -= 1
    if (depth === 0 && /\s/.test(ch)) {
      if (cur) out.push(cur)
      cur = ''
    } else {
      cur += ch
    }
  }
  if (cur) out.push(cur)
  return out
}

/** The value of the `prop` declaration of a rule body, null when absent. */
function valueIn(body: string, prop: string): string | null {
  const m = new RegExp(`(^|[;\\s])${prop}\\s*:\\s*([^;}]+)`).exec(body)
  return m ? m[2]!.trim() : null
}

test('MT.18 (NH70c): the times row is a child of the plot grid, not a sibling after it, its two moments and the hidden block unchanged', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chartNamed(en('node-usage-cpu'))
  const plots = [...c.querySelectorAll('.node-history-plot')]
  expect(plots).toHaveLength(1)
  const times = [...c.querySelectorAll('.node-history-times')]
  expect(times).toHaveLength(1)
  expect(
    times[0]!.parentElement,
    "the times row is the plot's own child, not a sibling after it",
  ).toBe(plots[0]!)
  const moments = [...times[0]!.querySelectorAll('time')]
  expect(moments.map((t) => t.dateTime)).toEqual([
    new Date(T0 * 1000).toISOString(),
    new Date((T0 + 3 * 120) * 1000).toISOString(),
  ])
  expect(moments.map((t) => t.textContent)).toEqual([
    shown(T0),
    shown(T0 + 3 * 120),
  ])
  expect(
    times[0]!.closest('[aria-hidden="true"]'),
    'the times stay inside the drawing block hidden from the tree',
  ).not.toBeNull()
})

test("MT.18 (NH70c): the plot grid's label column is one shared width, not plain auto", () => {
  const plot = declsOf('.node-history-plot')
  const cols = /grid-template-columns\s*:\s*([^;}]+)/.exec(plot)
  expect(cols, 'the plot declares grid-template-columns').not.toBeNull()
  const cols2 = tracks(cols![1]!)
  expect(
    cols2.length,
    'a label column and the plot column',
  ).toBeGreaterThanOrEqual(2)
  expect(
    cols2[0]!.replace(/\s+/g, ' ').trim(),
    'the label column is a width every chart takes the same, not plain auto',
  ).not.toBe('auto')
})

test('MT.18 (NH70c): the times rule stands in the plot grid at row 3, column 2, and spans no full width', () => {
  const times = declsOf('.node-history-times')
  expect(times, 'the times rule is on the sheet').not.toBe('')
  const norm = (v: string) => v.replace(/\s+/g, ' ').trim()
  const area = valueIn(times, 'grid-area')
  const column =
    valueIn(times, 'grid-column') ?? valueIn(times, 'grid-column-start')
  const row = valueIn(times, 'grid-row') ?? valueIn(times, 'grid-row-start')
  const placed =
    (area !== null && /^3 \/ 2(?:\s|$|\/)/.test(norm(area))) ||
    (column !== null &&
      row !== null &&
      (norm(column) === '2' || norm(column) === '2 / 3') &&
      (norm(row) === '3' || norm(row) === '3 / 4'))
  expect(
    placed,
    'the times row stands at row 3, column 2 of the plot grid',
  ).toBe(true)
  expect(
    norm(times),
    'the times rule declares no full-width column span',
  ).not.toMatch(
    /grid-(?:column|area)\s*:\s*[^;{}]*\b(?:1\s*\/\s*(?:-1|3)|span\s+2)\b/,
  )
})
