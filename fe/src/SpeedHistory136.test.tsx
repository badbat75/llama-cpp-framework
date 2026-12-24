// Brief 136 (fe/briefs/136-speed-charts.md), slice SH8b: the speeds' history
// windows, `#/speeds` (every configuration) and `#/speeds/<config>` (one).
// "136 LT136.n" is the brief's criterion n. jsdom draws no boxes and applies
// no sheet: widths, edges and forced colours (LT136.26) are the UX check's.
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
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'
import { showTab, signIn } from './test/logWindow.ts'
import {
  answer as speedsAnswer,
  speeds as configuration,
} from './test/speeds.ts'
import { type Obj } from './test/traffic.tsx'

const NOW = Date.parse('2026-12-23T12:00:00Z')
const NOW_S = NOW / 1000
const HOUR = 3600
const DAY = 86400

const C1 = 'aaaaaaa1'
const C2 = 'aaaaaaa2'
const C3 = 'aaaaaaa3'
const I1 = '0f902a3d'
const I2 = '5b1e09aa'
const GONE = 'dead0001'

const SPEEDS = '/api/gateway/speeds'
const LIST = '/api/gateway/speeds/configurations'
const ROUTES = '/api/gateway/routes'
/** 138 SP138.14: what the windows read for running and silent ones. */
const LIVE_READ = '/api/gateway/speeds?range=5m&poll=1'
/** C1 running on I1. */
const running = (over: Obj = {}) =>
  configuration({ config: C1, name: 'Swift', instances: [I1], ...over })
const INSTANCES = '/api/instances'

const RANGE: Record<string, { step: number; places: number }> = {
  '1h': { step: 5, places: 720 },
  '4h': { step: 20, places: 720 },
  '24h': { step: 120, places: 720 },
  '7d': { step: 900, places: 672 },
  '30d': { step: 3600, places: 720 },
  '1y': { step: DAY, places: 366 },
}
const startOf = (range: string) =>
  NOW_S - RANGE[range]!.places * RANGE[range]!.step

/** The points of one chart: `set` maps a place to its rate and context. */
type Set_ = Record<number, [rate: number, context: number | null]>
const line = (range: string, set: Set_ = {}) =>
  Array.from({ length: RANGE[range]!.places }, (_, i) =>
    i in set
      ? {
          t: startOf(range) + i * RANGE[range]!.step,
          rate: set[i]![0],
          context: set[i]![1],
        }
      : null,
  )

type Over = {
  prefill?: Set_
  generation?: Set_
  [key: string]: unknown
}
/** One configuration of a history answer, the route's shape. */
const series = (range: string, over: Over = {}): Obj => ({
  config: C1,
  name: 'Swift',
  engine: 'strata',
  instances: [I1],
  untimed: 0,
  average: {
    prefill: { rate: 790.2, context: 40100 },
    generation: { rate: 41.72, context: 40100 },
  },
  marks: [],
  ...over,
  prefill: line(range, over.prefill ?? { 10: [812, 9000], 11: [400, 9000] }),
  generation: line(range, over.generation ?? { 10: [40, 41200] }),
})
const history = (range: string, ...configurations: Obj[]) =>
  reply(200, {
    range,
    step: RANGE[range]!.step,
    start: startOf(range),
    configurations,
  })

const listed = (over: Obj = {}): Obj => ({
  config: C1,
  name: 'Swift',
  engine: 'strata',
  instances: [I1],
  first: NOW_S - 30 * DAY,
  last: NOW_S - HOUR,
  ...over,
})
const list =
  (...configurations: Obj[]) =>
  () =>
    reply(200, { configurations })

const instance = (id: string, label: string | null, port: number): Obj => ({
  id,
  label,
  engine: 'strata',
  serverProfile: 'p',
  state: 'active',
  port,
  tags: [],
  instanceTags: [],
  boot: false,
  removable: false,
  instanceProfile: null,
  hostname: null,
  converged: true,
  reason: null,
  pendingRestart: false,
})
const TWO = [instance(I1, 'Left', 23622), instance(I2, null, 23624)]

type Read = {
  range: string
  config: string | null
  instance: string | null
  poll: boolean
}
type Answer = (read: Read) => Response | Promise<Response>
const good: Answer = (r) =>
  history(r.range, series(r.range, { config: r.config! }))

const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })
const FAIL = refusal(502, 'client-other')
const DOWN = refusal(503, 'metrics-unavailable')
const ENDED = refusal(401, 'session-required')
const REVOKED = refusal(403, 'session-not-administrator')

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
  vi.unstubAllEnvs()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(document, 'hidden')
  localStorage.clear()
  startAt('')
})

// Node's, under a fake clock still real; the app config has no Node types.
declare const setImmediate: (done: (value?: unknown) => void) => void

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
  {
    answer = good,
    live = () => speedsAnswer([running()]),
    ...options
  }: BffOptions & {
    answer?: Answer
    live?: () => Response | Promise<Response>
  } = {},
) {
  startAt(hash)
  const ctx = { answer, live, reads: [] as Read[] }
  const bff = fakeBff({
    instances: [instance(I1, 'Left', 23622)] as never,
    gatewaySpeedsList: list(listed()),
    gatewaySpeeds: () => {
      const path = bff.calls.at(-1)!.path
      const q = new URLSearchParams(path.split('?')[1])
      if (q.get('range') === '5m') return ctx.live()
      const read = {
        range: q.get('range')!,
        config: q.get('config'),
        instance: q.get('instance'),
        poll: q.get('poll') === '1',
      }
      ctx.reads.push(read)
      return ctx.answer(read)
    },
    ...options,
  })
  render(<App />)
  await settle()
  return Object.assign(ctx, { bff })
}
type Page = Awaited<ReturnType<typeof open>>
const liveReads = (page: Page) =>
  page.bff.calls.filter((c) => c.path === LIVE_READ)
const asked = (page: Page, path: string) =>
  page.bff.calls.filter((c) => c.path.split('?')[0] === path)

const main = () => screen.getByRole('main')
const h1 = () => within(main()).getByRole('heading', { level: 1 })
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const says = (words: string) => text(main()).includes(words)
const sectionNames = () =>
  [...main().querySelectorAll('section')].map((s) =>
    text(s.querySelector('h2')),
  )
const chart = (key: string): HTMLElement => {
  const found = [...main().querySelectorAll('section')].find(
    (s) => text(s.querySelector('h2')) === en(key),
  )
  expect(found, `the section ${en(key)}`).toBeDefined()
  return found!
}
const CHARTS = ['speeds-prefill', 'speeds-generation', 'speeds-length']
/** An empty range or history is its one sentence: no chart, no second word
 * for it (design review). */
function alone() {
  expect(sectionNames()).toEqual([])
  expect(main().querySelector('svg[preserveAspectRatio="none"]')).toBeNull()
  expect(says(en('node-history-no-samples'))).toBe(false)
}
const drawing = (key: string) => chart(key).querySelector('svg:not(.icon)')!
const runs = (key: string) => [
  ...drawing(key).querySelectorAll('path.node-history-avg'),
]
/** The two times under a plot, outside the Figures. */
const ends = (key: string) =>
  [...chart(key).querySelectorAll('time')].filter(
    (e) => e.closest('details') === null,
  )
const iso = (sec: number) => new Date(sec * 1000).toISOString()
const shown = (sec: number) =>
  new Date(sec * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
const clock = (ms: number) =>
  new Date(ms).toLocaleTimeString(undefined, { timeStyle: 'medium' })
const radio = (name: string) =>
  within(main()).getByRole('radio', { name }) as HTMLInputElement
const rangeRadio = (r: string) => radio(en(`node-history-range-${r}`))
async function pick(name: string) {
  fireEvent.click(radio(name))
  await settle()
}
const pickRange = (r: string) => pick(en(`node-history-range-${r}`))
const live = () =>
  within(main()).getByRole('switch', {
    name: en('node-usage-live'),
  }) as HTMLInputElement
async function toggleLive() {
  fireEvent.click(live())
  await settle()
}
const strip = () =>
  main().querySelector('.logs-strip [role="status"]')!.textContent
const readAgain = () =>
  within(main()).getByRole('button', { name: en('read-again') })
const signedOutPage = () =>
  document.querySelector('input[type="password"]') !== null

const ONE = `#/speeds/${C1}`
const RANGES = ['1h', '4h', '24h', '7d', '30d', '1y']

// ── .13 Addresses and the window ────────────────────────────────────────

test.each([
  '#/speeds/',
  '#/speeds/nonsense',
  '#/speeds/aaaaaaa',
  '#/speeds/aaaaaaa11',
  `#/speeds/${C1}/x`,
  '#/speeds/%zz',
])(
  '136 LT136.13: %s says it names no configuration, links to the list and reads nothing',
  async (hash) => {
    const page = await open(hash)
    expect(says(en('speeds-unknown'))).toBe(true)
    const all = within(main()).getByRole('link', { name: en('speeds-all') })
    expect(all.getAttribute('href')).toBe('#/speeds')
    await tick(HOUR * 1000)
    for (const path of [SPEEDS, LIST, ROUTES, INSTANCES])
      expect(asked(page, path), path).toEqual([])
  },
)

test.each([
  ['#/speeds', () => en('speeds-history')],
  [ONE, () => en('speeds-title-of', 'Swift')],
])(
  '136 LT136.13, .16: %s is one main with no header and menu, named by its h1 and the title',
  async (hash, name) => {
    await open(hash)
    expect(screen.getAllByRole('main')).toHaveLength(1)
    expect(h1().textContent).toBe(name())
    expect(document.title).toBe(en('page-title', name()))
    expect(document.activeElement).toBe(h1())
    for (const role of ['banner', 'navigation', 'contentinfo'])
      expect(screen.queryByRole(role), role).toBeNull()
    for (const sel of ['.skip-link', '.menu-button', '.session', '.banner'])
      expect(document.querySelector(sel), sel).toBeNull()
  },
)

test.each(['#/speeds', ONE])(
  '136 LT136.13: %s signed out is the sign-in page, and after it the same address',
  async (hash) => {
    const page = await open(hash, { session: 'signed-out' })
    expect(signedOutPage()).toBe(true)
    expect(asked(page, LIST)).toEqual([])
    signIn(main())
    await settle()
    expect(window.location.hash).toBe(hash)
    expect(asked(page, LIST)).toHaveLength(1)
    expect(h1().textContent).toBe(
      hash === ONE ? en('speeds-title-of', 'Swift') : en('speeds-history'),
    )
  },
)

// ── .14, .15 The list ───────────────────────────────────────────────────

test.each<[string, () => Response | Promise<Response>, string]>([
  ['503', DOWN, 'speeds-unavailable'],
  ['502 (an older observer)', FAIL, 'node-history-failed'],
  [
    '404 (an older web service)',
    refusal(404, 'unknown-route'),
    'node-history-failed',
  ],
  [
    'no answer',
    () => Promise.reject(new TypeError('offline')),
    'node-history-failed',
  ],
  ['a body of another shape', () => reply(200, {}), 'node-history-failed'],
])(
  '136 LT136.15: the list read %s says so with Read again, which reads again',
  async (_name, answer, key) => {
    let now = answer
    const page = await open('#/speeds', { gatewaySpeedsList: () => now() })
    expect(says(en(key))).toBe(true)
    await tick(HOUR * 1000)
    expect(asked(page, LIST)).toHaveLength(1)
    now = list(listed())
    fireEvent.click(readAgain())
    await settle()
    expect(says(en(key))).toBe(false)
    expect(within(main()).getByRole('link', { name: 'Swift' })).toBeTruthy()
  },
)

test.each([
  ['401', ENDED, 'signin-session-ended'],
  ['403', REVOKED, 'session-revoked'],
])(
  '136 LT136.15: the list read %s is the sign-in page',
  async (_name, answer, notice) => {
    await open('#/speeds', { gatewaySpeedsList: answer })
    expect(signedOutPage()).toBe(true)
    expect(says(en(notice))).toBe(true)
  },
)

test('136 LT136.15: loading says it reads; an empty history says so', async () => {
  const held = deferred()
  await open('#/speeds', { gatewaySpeedsList: () => held.promise })
  expect(says(en('speeds-list-loading'))).toBe(true)
  await act(async () => held.resolve(reply(200, { configurations: [] })))
  await settle()
  expect(says(en('speeds-list-empty'))).toBe(true)
  expect(says(en('speeds-list-loading'))).toBe(false)
  expect(within(main()).queryByRole('listitem')).toBeNull()
})

test('136 LT136.14: the latest answer first; name, engine, instances, last answer; a gone one is named by id and not offered now', async () => {
  const older = NOW_S - 2 * DAY
  await open('#/speeds', {
    gatewaySpeedsList: list(
      listed({
        config: C2,
        name: 'Removed-Model',
        engine: 'llama.cpp',
        instances: [GONE],
        last: older,
      }),
      listed(),
    ),
  })
  const ul = within(main()).getByRole('list')
  expect(ul.getAttribute('role')).toBe('list')
  const items = within(ul).getAllByRole('listitem')
  expect(items).toHaveLength(2)
  const [first, second] = items.map(text)
  const link = within(items[0]!).getByRole('link', { name: 'Swift' })
  expect(link.getAttribute('href')).toBe(ONE)
  expect(link.getAttribute('target')).toBeNull()
  expect(first).toContain(en('engine-name-strata'))
  expect(first).toContain('Left')
  expect(first).toContain(en('speeds-last-answer', shown(NOW_S - HOUR)))
  expect(first).not.toContain(en('speeds-not-offered'))
  expect(second).toContain('Removed-Model')
  expect(second).toContain(en('engine-name-llama.cpp'))
  expect(second).toContain(GONE)
  expect(second).toContain(en('speeds-last-answer', shown(older)))
  expect(second).toContain(en('speeds-not-offered'))
})

test('138 SP138.14, .27: with the live read failed nothing is called not running, nothing is said of it, and the list stands', async () => {
  await open('#/speeds', {
    live: FAIL,
    gatewaySpeedsList: list(listed({ config: C2 })),
  })
  expect(within(main()).getAllByRole('listitem')).toHaveLength(1)
  expect(says(en('speeds-not-offered'))).toBe(false)
  expect(says(en('node-history-failed'))).toBe(false)
})

test('136 LT136.14, .15: the three reads go together; the list waits for the first alone, and is read once', async () => {
  const held = deferred()
  const page = await open('#/speeds', { live: () => held.promise })
  expect(asked(page, LIST)).toHaveLength(1)
  expect(liveReads(page)).toHaveLength(1)
  expect(asked(page, ROUTES)).toHaveLength(0)
  expect(asked(page, INSTANCES)).toHaveLength(1)
  expect(within(main()).getAllByRole('listitem')).toHaveLength(1)
  await tick(HOUR * 1000)
  expect(asked(page, LIST)).toHaveLength(1)
  expect(page.reads).toEqual([])
  expect(within(main()).queryByRole('switch')).toBeNull()
})

test('136 LT136.14: the last answer is written in the browser’s zone', async () => {
  vi.stubEnv('TZ', 'Asia/Tokyo')
  await open('#/speeds')
  const tokyo = new Date((NOW_S - HOUR) * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
    timeZone: 'Asia/Tokyo',
  })
  expect(says(en('speeds-last-answer', tokyo))).toBe(true)
})

// ── .16 to .18 Who it is, the bar, the instances ────────────────────────

test('136 LT136.16: a configuration in neither the history nor the live answer is unknown (138 SP138.14), and no speeds are read', async () => {
  const page = await open(`#/speeds/${C3}`)
  expect(says(en('speeds-unknown'))).toBe(true)
  expect(
    within(main()).getByRole('link', { name: en('speeds-all') }),
  ).toBeTruthy()
  expect(page.reads).toEqual([])
})

test('136 LT136.16, .22: a configuration only in the live answer (138 SP138.14) is read at 24 hours and says it has no history yet; the timer brings the charts', async () => {
  const page = await open(ONE, {
    gatewaySpeedsList: list(),
    answer: (r) => history(r.range),
  })
  expect(h1().textContent).toBe(en('speeds-title-of', 'Swift'))
  expect(page.reads).toEqual([
    { range: '24h', config: C1, instance: null, poll: false },
  ])
  expect(says(en('speeds-empty'))).toBe(true)
  expect(says(en('speeds-range-empty'))).toBe(false)
  alone()
  page.answer = good
  await tick(120_000)
  expect(says(en('speeds-empty'))).toBe(false)
  expect(runs('speeds-generation')).toHaveLength(1)
})

test('136 LT136.16: the line under the bar says since when it is recorded, not the last answer, and ends with All configurations (design review)', async () => {
  await open(ONE)
  const all = within(main()).getByRole('link', { name: en('speeds-all') })
  const under = all.closest('.muted')!
  expect(under, 'the muted line').not.toBeNull()
  const words = text(under)
  for (const part of [
    en('engine-name-strata'),
    'Left',
    en('speeds-since', shown(NOW_S - 30 * DAY)),
  ])
    expect(words, part).toContain(part)
  expect(words).not.toContain(en('speeds-last-answer').split('{0}')[0]!)
  expect(words.endsWith(en('speeds-all'))).toBe(true)
})

test('136 LT136.16: a configuration only in the live answer says no since when (design review)', async () => {
  await open(ONE, { gatewaySpeedsList: list() })
  expect(
    within(main()).getByRole('link', { name: en('speeds-all') }),
  ).toBeTruthy()
  expect(says(en('speeds-since').split('{0}')[0]!)).toBe(false)
})

test('136 LT136.16: a renamed or removed configuration is named by the history, with its engine, its gone instance’s id and not offered now', async () => {
  await open(ONE, {
    live: () => speedsAnswer([]),
    gatewaySpeedsList: list(listed({ name: 'Old-Name', instances: [GONE] })),
  })
  expect(h1().textContent).toBe(en('speeds-title-of', 'Old-Name'))
  for (const words of [en('engine-name-strata'), GONE])
    expect(says(words), words).toBe(true)
  expect(says(en('speeds-not-offered'))).toBe(true)
  expect(says(en('speeds-last-answer', shown(NOW_S - HOUR)))).toBe(false)
  const all = within(main()).getByRole('link', { name: en('speeds-all') })
  expect(all.getAttribute('href')).toBe('#/speeds')
})

test.each([
  ['an hour ago', HOUR, '24h'],
  ['25 hours ago', 25 * HOUR, '7d'],
  ['8 days ago', 8 * DAY, '30d'],
  ['31 days ago', 31 * DAY, '1y'],
  ['400 days ago', 400 * DAY, '1y'],
])(
  '136 LT136.17: a last answer %s (%i s) arrives at the range %s, without poll',
  async (_name, ago, range) => {
    const page = await open(ONE, {
      gatewaySpeedsList: list(listed({ last: NOW_S - ago })),
    })
    expect(page.reads).toEqual([
      { range, config: C1, instance: null, poll: false },
    ])
    expect(rangeRadio(range).checked).toBe(true)
  },
)

test('136 LT136.17: the bar is h1, the six ranges, Updated at, Live updates On', async () => {
  await open(ONE)
  const set = rangeRadio('1h').closest('fieldset')!
  expect(text(set.querySelector('legend'))).toBe(en('node-history-range'))
  expect(
    [...set.querySelectorAll('input')].map((i) => text(i.labels![0]!)),
  ).toEqual(RANGES.map((r) => en(`node-history-range-${r}`)))
  expect(within(main()).queryByRole('radio', { name: /5 minutes/ })).toBeNull()
  const updated = within(main()).getByText(en('node-usage-updated', clock(NOW)))
  const order = [h1(), rangeRadio('1h'), updated, live()]
  for (let i = 1; i < order.length; i++)
    expect(
      order[i - 1]!.compareDocumentPosition(order[i]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
  expect(live().checked).toBe(true)
})

test.each(RANGES)(
  '136 LT136.17: choosing %s reads it once without poll and keeps it',
  async (range) => {
    const page = await open(ONE)
    await pickRange(range === '24h' ? '7d' : '24h')
    page.reads.length = 0
    await pickRange(range)
    expect(page.reads).toEqual([
      { range, config: C1, instance: null, poll: false },
    ])
    expect(rangeRadio(range).checked).toBe(true)
    page.reads.length = 0
    await tick(3600_000)
    expect(page.reads.length).toBeGreaterThan(0)
    for (const r of page.reads) expect([r.range, r.poll]).toEqual([range, true])
  },
)

test('136 LT136.18: one instance gives no choice of instance', async () => {
  await open(ONE)
  expect(sectionNames()).toEqual(CHARTS.map((k) => en(k)))
  expect(
    within(main()).queryByRole('radio', {
      name: en('speeds-instances-all'),
    }),
  ).toBeNull()
  expect(main().querySelectorAll('fieldset')).toHaveLength(1)
})

test('136 LT136.18: two instances are radios, All checked; a choice reads with instance= and stays through the timer', async () => {
  const page = await open(ONE, {
    instances: TWO as never,
    gatewaySpeedsList: list(listed({ instances: [I1, I2] })),
  })
  const set = radio(en('speeds-instances-all')).closest('fieldset')!
  expect(text(set.querySelector('legend'))).toBe(en('speeds-instances'))
  const other = en('instance-name-auto', 'strata', '23624')
  expect(
    [...set.querySelectorAll('input')].map((i) => [
      text(i.labels![0]!),
      i.checked,
    ]),
  ).toEqual([
    [en('speeds-instances-all'), true],
    ['Left', false],
    [other, false],
  ])
  page.reads.length = 0
  await pick(other)
  expect(page.reads).toEqual([
    { range: '24h', config: C1, instance: I2, poll: false },
  ])
  page.reads.length = 0
  await tick(120_000)
  expect(page.reads).toEqual([
    { range: '24h', config: C1, instance: I2, poll: true },
  ])
  page.reads.length = 0
  await pick(en('speeds-instances-all'))
  expect(page.reads).toEqual([
    { range: '24h', config: C1, instance: null, poll: false },
  ])
})

// ── .19, .20 The charts ─────────────────────────────────────────────────

test('136 LT136.19: three sections, a gap draws nothing and no 0, a real 0 is on the bottom', async () => {
  await open(ONE, {
    answer: (r) =>
      history(
        r.range,
        series(r.range, {
          prefill: {
            0: [500, 1000],
            1: [500, 1000],
            100: [1000, 1000],
          },
          generation: { 7: [0, 1000] },
        }),
      ),
  })
  expect(sectionNames()).toEqual(CHARTS.map((k) => en(k)))
  for (const k of CHARTS) {
    expect(drawing(k).getAttribute('viewBox'), k).toBe('0 0 720 100')
    expect(drawing(k).closest('[aria-hidden="true"]'), k).not.toBeNull()
    expect(drawing(k).querySelector('path.node-history-edge'), k).toBeNull()
  }
  expect(runs('speeds-prefill').map((p) => p.getAttribute('d'))).toEqual([
    expect.stringMatching(/^M ?0[ ,]50 H ?1 V ?50 H ?2$/),
    expect.stringMatching(/^M ?100[ ,]0 H ?101$/),
  ])
  expect(runs('speeds-generation')[0]!.getAttribute('d')).toMatch(
    /^M ?7[ ,]100\b/,
  )
})

test('136 LT136.19: each plot writes a round top of its own', async () => {
  await open(ONE, {
    answer: (r) =>
      history(
        r.range,
        series(r.range, {
          prefill: { 1: [1240, 41200] },
          generation: { 1: [61.6, 41200] },
        }),
      ),
  })
  expect(text(chart('speeds-prefill'))).toContain((1500).toLocaleString())
  expect(text(chart('speeds-generation'))).toContain('75')
  expect(text(chart('speeds-length'))).toContain((50000).toLocaleString())
})

test('136 LT136.19: the length is generation’s context, prefill’s where generation has none', async () => {
  await open(ONE, {
    answer: (r) =>
      history(
        r.range,
        series(r.range, {
          prefill: { 0: [500, 9000], 1: [500, 5000], 2: [500, null] },
          generation: { 0: [40, 10000] },
        }),
      ),
  })
  // Top 10,000: place 0 on the top (generation's), place 1 at half
  // (prefill's), place 2 nothing.
  expect(runs('speeds-length').map((p) => p.getAttribute('d'))).toEqual([
    expect.stringMatching(/^M ?0[ ,]0 H ?1 V ?50 H ?2$/),
  ])
})

test.each(['24h', '7d'])(
  '136 LT136.19: at %s the two times under each plot are the range’s ends, not the work’s',
  async (range) => {
    vi.stubEnv('TZ', 'Asia/Tokyo')
    await open(ONE)
    await pickRange(range)
    const from = startOf(range)
    for (const k of CHARTS) {
      const got = ends(k)
      expect(
        got.map((e) => e.getAttribute('datetime')),
        k,
      ).toEqual([iso(from), iso(NOW_S)])
      expect(got.map(text), k).toEqual([shown(from), shown(NOW_S)])
    }
  },
)

test('136 LT136.19: at 1 year the ends are dates alone, in UTC, the right one the day of the step still filling (review)', async () => {
  vi.stubEnv('TZ', 'America/Los_Angeles')
  vi.setSystemTime(Date.parse('2026-12-23T12:00:00Z'))
  const today = Date.parse('2026-12-23T00:00:00Z') / 1000
  const from = today - 365 * DAY
  await open(ONE, {
    answer: (r) =>
      reply(200, {
        range: r.range,
        step: DAY,
        start: from,
        configurations: [series(r.range)],
      }),
  })
  await pickRange('1y')
  const date = (sec: number) =>
    new Date(sec * 1000).toLocaleDateString(undefined, {
      dateStyle: 'medium',
      timeZone: 'UTC',
    })
  const got = ends('speeds-generation')
  expect(got.map(text)).toEqual([date(from), date(today)])
  expect(got.map((e) => e.getAttribute('datetime')!.slice(0, 10))).toEqual(
    [from, today].map((sec) => iso(sec).slice(0, 10)),
  )
})

test('136 LT136.19: under 1 year the right end is the moment the step still filling closes (review)', async () => {
  const from = startOf('24h') + 60
  await open(ONE, {
    answer: (r) =>
      reply(200, {
        range: r.range,
        step: 120,
        start: from,
        configurations: [series(r.range)],
      }),
  })
  expect(ends('speeds-generation').map(text)).toEqual([
    shown(from),
    shown(NOW_S + 60),
  ])
})

test('136 LT136.20: each speed chart says its average speed and length from the sums; the length has its note', async () => {
  await open(ONE)
  expect(says(en('speeds-summary', '790', (40100).toLocaleString()))).toBe(true)
  expect(text(chart('speeds-prefill'))).toContain(
    en('speeds-summary', '790', (40100).toLocaleString()),
  )
  expect(text(chart('speeds-generation'))).toContain(
    en('speeds-summary', '41.7', (40100).toLocaleString()),
  )
  expect(text(chart('speeds-length'))).toContain(en('speeds-length-note'))
})

test('136 LT136.20: with no average there is no sentence, never the mean of the points; a chart with no point says no samples', async () => {
  await open(ONE, {
    answer: (r) =>
      history(
        r.range,
        series(r.range, {
          average: { prefill: null, generation: null },
          generation: {},
        }),
      ),
  })
  const start = en('speeds-summary').split('{0}')[0]!
  expect(text(chart('speeds-prefill'))).not.toContain(start)
  expect(text(chart('speeds-generation'))).toContain(
    en('node-history-no-samples'),
  )
  expect(text(chart('speeds-generation'))).not.toContain(start)
})

// ── .21 Figures ─────────────────────────────────────────────────────────

test('136 LT136.21: prefill and generation have Figures, the length none; a run of gaps is one row', async () => {
  const page = await open(ONE, {
    answer: (r) =>
      history(
        r.range,
        series(r.range, {
          prefill: { 10: [812, 41200], 20: [400, 9000] },
        }),
      ),
  })
  expect(chart('speeds-length').querySelector('summary')).toBeNull()
  expect(chart('speeds-generation').querySelector('summary')).not.toBeNull()
  fireEvent.click(chart('speeds-prefill').querySelector('summary')!)
  await settle()
  expect(live().checked).toBe(false)
  expect(says(en('metric-figures-paused'))).toBe(true)
  const table = chart('speeds-prefill').querySelector('table')!
  expect([...table.querySelectorAll('thead th')].map(text)).toEqual([
    en('node-history-time'),
    en('speeds-column'),
    en('speeds-length-column'),
  ])
  const rows = [...table.querySelectorAll('tbody tr')]
  expect(rows).toHaveLength(5)
  expect(text(rows[1]!)).toContain('812')
  expect(text(rows[1]!)).toMatch(/41\D?200/)
  const at = (i: number) => startOf('24h') + i * 120
  expect(rows[1]!.querySelector('time')!.getAttribute('datetime')).toBe(
    iso(at(10)),
  )
  const gapWords = en('speeds-gap').split('{0}')[0]!
  expect(text(rows[2]!)).toContain(gapWords)
  expect(
    [...rows[2]!.querySelectorAll('time')].map((e) =>
      e.getAttribute('datetime'),
    ),
  ).toEqual([iso(at(11)), iso(at(20))])
  page.reads.length = 0
  await tick(3600_000)
  expect(page.reads).toEqual([])
})

// ── .22 Nothing in the range ────────────────────────────────────────────

test.each<[string, (range: string) => Obj[]]>([
  ['no configuration', () => []],
  [
    'no point',
    (range) => [
      series(range, {
        average: { prefill: null, generation: null },
        prefill: {},
        generation: {},
      }),
    ],
  ],
])(
  '136 LT136.22: a range answered with %s says to choose a longer one, at 1 year that the year had none',
  async (_name, configurations) => {
    await open(ONE, {
      answer: (r) => history(r.range, ...configurations(r.range)),
    })
    expect(says(en('speeds-range-empty'))).toBe(true)
    expect(says(en('speeds-empty'))).toBe(false)
    alone()
    await pickRange('1y')
    expect(says(en('speeds-range-empty-year'))).toBe(true)
    expect(says(en('speeds-range-empty'))).toBe(false)
    alone()
  },
)

test('136 LT136.22: an instance with nothing in the range says so', async () => {
  await open(ONE, {
    instances: TWO as never,
    gatewaySpeedsList: list(listed({ instances: [I1, I2] })),
    answer: (r) => (r.instance === null ? good(r) : history(r.range)),
  })
  expect(says(en('speeds-range-empty'))).toBe(false)
  await pick('Left')
  expect(says(en('speeds-range-empty'))).toBe(true)
  alone()
})

test('136 LT136.22: once the timer brought charts to a configuration only in the live answer, a range or an instance with nothing says the range is empty, not that there is no history (review)', async () => {
  const page = await open(ONE, {
    instances: TWO as never,
    live: () =>
      speedsAnswer([running({ instances: [I1, I2], current: [I1, I2] })]),
    gatewaySpeedsList: list(),
    answer: (r) => history(r.range),
  })
  expect(says(en('speeds-empty'))).toBe(true)
  page.answer = good
  await tick(120_000)
  expect(runs('speeds-generation')).toHaveLength(1)
  page.answer = (r) => history(r.range)
  await pickRange('7d')
  expect(says(en('speeds-range-empty'))).toBe(true)
  expect(says(en('speeds-empty'))).toBe(false)
  await pickRange('24h')
  await pick('Left')
  expect(says(en('speeds-range-empty'))).toBe(true)
  expect(says(en('speeds-empty'))).toBe(false)
})

test('136 LT136.22: the scope stands under the charts; answers without timings are counted only above 0', async () => {
  const page = await open(ONE)
  expect(says(en('speeds-scope'))).toBe(true)
  expect(says(en('speeds-untimed').split('{0}')[0]!)).toBe(false)
  page.answer = (r) =>
    history(
      r.range,
      series(r.range, {
        untimed: 1234,
        average: { prefill: null, generation: null },
        prefill: {},
        generation: {},
      }),
    )
  await pickRange('7d')
  expect(says(en('speeds-untimed', (1234).toLocaleString()))).toBe(true)
  expect(says(en('speeds-scope'))).toBe(true)
  alone()
})

// ── .23 Changes ─────────────────────────────────────────────────────────

const mark = (at: number, kind: string, over: Obj = {}): Obj => ({
  t: startOf('24h') + at * 120,
  instance: I1,
  kind,
  version: kind === 'version' ? '0.1.92' : null,
  ...over,
})
const verticals = (key: string) =>
  [...drawing(key).querySelectorAll('line')].filter(
    (l) => l.getAttribute('x1') === l.getAttribute('x2'),
  )
const changes = () =>
  [...main().querySelectorAll('h2')].find(
    (h) => text(h) === en('speeds-changes'),
  )
const changeRows = () => {
  const h2 = changes()
  expect(h2, 'the Changes heading').toBeDefined()
  return [...h2!.parentElement!.querySelectorAll('li')]
}
/** The numbers standing over a plot's lines: the drawing's bare numbers, its
 * axis 0 aside. */
const labels = (key: string) =>
  [...chart(key).querySelectorAll('[aria-hidden="true"] *')]
    .filter(
      (e) =>
        e.childElementCount === 0 && /^[1-9]\d*(\u2013\d+)?$/.test(text(e)),
    )
    .map(text)
/** The number that opens a change's row, hidden from readers. */
const rowNumbers = () =>
  changeRows().map((li) => {
    const first = li.firstElementChild!
    expect(first.getAttribute('aria-hidden')).toBe('true')
    return text(first)
  })
const marked =
  (marks: Obj[]): Answer =>
  (r) =>
    history(r.range, series(r.range, { marks }))

test('136 LT136.23: each change is a line at its step on all three plots and a row in words, newest first', async () => {
  await open(ONE, {
    answer: marked([mark(600, 'version'), mark(100, 'settings')]),
  })
  for (const k of CHARTS) {
    const at = verticals(k)
      .map((l) => Number(l.getAttribute('x1')))
      .sort((a, b) => a - b)
    expect(at, k).toHaveLength(2)
    expect(Math.floor(at[0]!), k).toBe(100)
    expect(Math.floor(at[1]!), k).toBe(600)
  }
  const rows = changeRows()
  expect(rows).toHaveLength(2)
  expect(text(rows[0]!)).toContain(en('speeds-change-version', '0.1.92'))
  expect(text(rows[0]!)).toContain(shown(startOf('24h') + 600 * 120))
  expect(text(rows[1]!)).toContain(en('speeds-change-settings'))
  expect(text(rows[1]!)).toContain(shown(startOf('24h') + 100 * 120))
  // One instance: it is not named.
  expect(text(rows[0]!)).not.toContain('Left')
})

test.each<[string, number[], string[], string[]]>([
  ['far apart', [600, 100], ['1', '2'], ['2', '1']],
  ['two at one step', [600, 100, 100], ['1', '2'], ['2', '1', '1']],
  // 6 % of 720 places is 43.2.
  ['43 places apart', [143, 100], ['1\u20132'], ['2', '1']],
  ['44 places apart', [144, 100], ['1', '2'], ['2', '1']],
  [
    'three close and one far',
    [600, 140, 120, 100],
    ['1\u20133', '4'],
    ['4', '3', '2', '1'],
  ],
])(
  '136 LT136.23: changes %s are numbered from the oldest, over the line on every plot and before their row (design review)',
  async (_name, places, over, rows) => {
    await open(ONE, {
      answer: marked(places.map((p) => mark(p, 'settings'))),
    })
    for (const k of CHARTS) expect(labels(k), k).toEqual(over)
    expect(rowNumbers()).toEqual(rows)
  },
)

test('136 LT136.23: with All showing two instances a row names its instance', async () => {
  await open(ONE, {
    instances: TWO as never,
    gatewaySpeedsList: list(listed({ instances: [I1, I2] })),
    answer: marked([mark(600, 'settings', { instance: I2 })]),
  })
  expect(text(changeRows()[0]!)).toContain(
    en('instance-name-auto', 'strata', '23624'),
  )
})

test.each<[string, Obj[]]>([
  ['none', []],
  ['one of an unknown kind', [mark(100, 'reboot')]],
  ['one before the range', [mark(-5, 'settings')]],
])(
  '136 LT136.23: marks: %s, so no line and no heading',
  async (_name, marks) => {
    await open(ONE, { answer: marked(marks) })
    expect(sectionNames()).toContain(en('speeds-prefill'))
    for (const k of CHARTS) {
      expect(verticals(k), k).toHaveLength(0)
      expect(labels(k), k).toEqual([])
    }
    expect(changes()).toBeUndefined()
  },
)

// ── .24 Live, and the session it does not keep ──────────────────────────

test.each([
  ['1h', 60],
  ['4h', 60],
  ['24h', 120],
  ['7d', 900],
  ['30d', 3600],
  ['1y', 3600],
])(
  '136 LT136.24: at %s the next read comes after %i s, with poll, and nothing else is asked',
  async (range, seconds) => {
    const page = await open(ONE)
    if (range !== '24h') await pickRange(range)
    page.reads.length = 0
    const before = page.bff.calls.length
    await tick(seconds * 1000 - 1)
    expect(page.reads).toEqual([])
    await tick(1)
    expect(page.reads).toEqual([
      { range, config: C1, instance: null, poll: true },
    ])
    // An open window keeps no session: the timer's reads are all it sends.
    expect(page.bff.calls.slice(before).map((c) => c.path)).toEqual([
      expect.stringMatching(/^\/api\/gateway\/speeds\?.*poll=1/),
    ])
  },
)

test('136 LT136.24: Live updates Off stops the reads; On reads at once; a range change still reads', async () => {
  const page = await open(ONE)
  await toggleLive()
  page.reads.length = 0
  await tick(3600_000)
  expect(page.reads).toEqual([])
  await pickRange('7d')
  expect(page.reads).toEqual([
    { range: '7d', config: C1, instance: null, poll: false },
  ])
  page.reads.length = 0
  await toggleLive()
  expect(page.reads).toEqual([
    { range: '7d', config: C1, instance: null, poll: true },
  ])
})

test('136 LT136.24: a hidden window reads nothing', async () => {
  const page = await open(ONE)
  showTab('hidden')
  page.reads.length = 0
  await tick(3600_000)
  expect(page.reads).toEqual([])
  showTab('visible')
  await settle()
  expect(page.reads).toHaveLength(1)
  expect(page.reads[0]!.poll).toBe(true)
})

test('136 LT136.24: a timer read still out when the range changes does not paint', async () => {
  const page = await open(ONE)
  const held = deferred()
  page.answer = () => held.promise
  await tick(120_000)
  page.answer = good
  await pickRange('7d')
  const before = drawing('speeds-prefill').getAttribute('viewBox')
  await act(async () => held.resolve(history('24h', series('24h'))))
  await settle()
  expect(before).toBe('0 0 672 100')
  expect(drawing('speeds-prefill').getAttribute('viewBox')).toBe(before)
})

// ── .25 Failures and the session ────────────────────────────────────────

test.each<[string, Answer, string]>([
  ['503', DOWN, 'speeds-unavailable'],
  ['502', FAIL, 'node-history-failed'],
  [
    'a body of another shape',
    () => reply(200, { range: '24h' }),
    'node-history-failed',
  ],
])(
  '136 LT136.25: a speeds read %s at arrival says so with Read again, and no timer runs',
  async (_name, answer, key) => {
    const page = await open(ONE, { answer })
    expect(says(en(key))).toBe(true)
    expect(sectionNames()).toEqual([])
    await tick(3600_000)
    expect(page.reads).toHaveLength(1)
    page.answer = good
    fireEvent.click(readAgain())
    await settle()
    expect(page.reads[1]).toEqual({
      range: '24h',
      config: C1,
      instance: null,
      poll: false,
    })
    expect(sectionNames()).toEqual(CHARTS.map((k) => en(k)))
  },
)

test('136 LT136.25: with the observer down the history read says unavailable too', async () => {
  await open(ONE, { gatewaySpeedsList: DOWN, answer: DOWN })
  expect(says(en('speeds-unavailable'))).toBe(true)
  expect(says(en('speeds-unknown'))).toBe(false)
  expect(readAgain()).toBeTruthy()
})

test('136 LT136.25: a failed range change is an alert', async () => {
  const page = await open(ONE)
  page.answer = FAIL
  await pickRange('7d')
  expect(within(main()).getByRole('alert').textContent).toBe(
    en('node-history-failed'),
  )
})

test.each<[string, Answer]>([
  ['502', FAIL],
  ['503', DOWN],
])(
  '136 LT136.25: a timer read %s keeps the charts, says since when, tries after 30 s and clears',
  async (_name, answer) => {
    const page = await open(ONE)
    page.answer = answer
    await tick(120_000)
    expect(strip()).toBe(en('metric-lost', clock(NOW)))
    expect(sectionNames()).toEqual(CHARTS.map((k) => en(k)))
    page.answer = good
    page.reads.length = 0
    await tick(29_999)
    expect(page.reads).toEqual([])
    await tick(1)
    expect(page.reads).toHaveLength(1)
    expect(strip()).toBe('')
  },
)

test('136 LT136.25: a session that ended keeps the charts and offers Sign in; after it the speeds are read and the h1 focused', async () => {
  const page = await open(ONE)
  page.answer = ENDED
  await tick(120_000)
  expect(strip()).toBe(en('metric-session-ended'))
  expect(sectionNames()).toEqual(CHARTS.map((k) => en(k)))
  page.reads.length = 0
  await tick(3600_000)
  expect(page.reads).toEqual([])
  page.answer = good
  fireEvent.click(
    within(main()).getByRole('button', { name: en('session-sign-in') }),
  )
  await settle()
  signIn(screen.getByRole('dialog'))
  await settle()
  expect(strip()).toBe('')
  expect(page.reads).toHaveLength(1)
  expect(document.activeElement).toBe(h1())
})

test('136 LT136.25: a 403 to a timer read is the sign-in page', async () => {
  const page = await open(ONE)
  page.answer = REVOKED
  await tick(120_000)
  expect(signedOutPage()).toBe(true)
  expect(says(en('session-revoked'))).toBe(true)
})

test.each([
  ['the list', { gatewaySpeedsList: ENDED }],
  ['the speeds', { answer: ENDED }],
])(
  '136 LT136.25: a 401 from %s at arrival is the sign-in page',
  async (_name, options) => {
    await open(ONE, options)
    expect(signedOutPage()).toBe(true)
    expect(says(en('signin-session-ended'))).toBe(true)
  },
)

// ── .27 Keyboard and names ──────────────────────────────────────────────

test('136 LT136.27: Tab goes the ranges, Live updates, All configurations, the instances, each Figures', async () => {
  await open(ONE, {
    instances: TWO as never,
    gatewaySpeedsList: list(listed({ instances: [I1, I2] })),
  })
  const stops = [
    ...main().querySelectorAll<HTMLElement>(
      'a[href], button, input, summary, [tabindex="0"]',
    ),
  ].filter(
    // A radio group is one stop: the checked one.
    (e) => !(e instanceof HTMLInputElement && e.type === 'radio') || e.checked,
  )
  expect(stops).toEqual([
    rangeRadio('24h'),
    live(),
    within(main()).getByRole('link', { name: en('speeds-all') }),
    radio(en('speeds-instances-all')),
    chart('speeds-prefill').querySelector('summary'),
    chart('speeds-generation').querySelector('summary'),
  ])
  for (const [key, el] of [
    ['speeds-prefill', stops[4]!],
    ['speeds-generation', stops[5]!],
  ] as const)
    expect(text(el)).toContain(en(key))
})

// ── Brief 137 (fe/briefs/137-before-and-after-a-change.md), slice SH10b:
// the averages before and after each change. "137 BA137.n" is its criterion.

type Fig = [rate: number, context: number] | null
const figure = (f: Fig) => f && { rate: f[0], context: f[1] }
const side = (answers: number, prefill: Fig, generation: Fig): Obj => ({
  answers,
  prefill: figure(prefill),
  generation: figure(generation),
})
const BEFORE = side(412, [790.2, 40100], [43.1, 40100])
const AFTER = side(2448, [812, 9000], [92, 61020])
const sided = (at: number, over: Obj = {}, kind = 'settings'): Obj =>
  mark(at, kind, { before: BEFORE, after: AFTER, ...over })

const section = () => {
  const h2 = changes()
  expect(h2, 'the Changes heading').toBeDefined()
  return h2!.parentElement!
}
const box = () => {
  const found = section().querySelector<HTMLElement>(
    ':scope > div.table-scroll',
  )
  expect(found, 'the table of changes').not.toBeNull()
  return found!
}
const groups = () => [...box().querySelectorAll<HTMLElement>('tbody')]
const rowsOf = (group: Element) => [...group.querySelectorAll('tr')]
const cellsOf = (row: Element) => [
  ...row.querySelectorAll<HTMLTableCellElement>('td'),
]
const muted = (el: Element) =>
  el.matches('.muted') || el.querySelector('.muted') !== null
/** A side's row: its name, the count under it and the cells' words. */
const sideRow = (row: Element) => {
  const th = row.querySelector('th')!
  expect(th.getAttribute('scope')).toBe('row')
  const count = text(th.querySelector('.muted'))
  return {
    name: text(th)
      .slice(0, text(th).length - count.length)
      .trim(),
    count,
    cells: cellsOf(row).map(text),
  }
}
const sidesOf = (group: Element) => rowsOf(group).slice(1).map(sideRow)
const TWO_LISTED = {
  instances: TWO as never,
  gatewaySpeedsList: list(listed({ instances: [I1, I2] })),
}

test('137 BA137.1: with a side on one change the section is the heading, one paragraph and the table, no list', async () => {
  await open(ONE, {
    answer: marked([mark(100, 'settings'), sided(600, { before: null })]),
  })
  const ps = [...section().querySelectorAll(':scope > p')].map(text)
  expect(ps).toEqual([
    `${en('speeds-changes-note')} ${en('speeds-changes-scope')}`,
  ])
  expect(section().querySelector(':scope > p')!.matches('.muted')).toBe(false)
  expect(section().querySelectorAll('table')).toHaveLength(1)
  expect(section().querySelector('li')).toBeNull()
})

test.each<[string, Obj]>([
  ['absent', {}],
  ['null', { before: null, after: null }],
  ['not objects', { before: 'x', after: 7 }],
  [
    'without a number of answers',
    { before: { answers: '412' }, after: { prefill: null } },
  ],
])(
  "137 BA137.1: sides %s everywhere leave today's list, with neither sentence",
  async (_name, sides) => {
    await open(ONE, { answer: marked([mark(100, 'settings', sides)]) })
    expect(changeRows()).toHaveLength(1)
    expect(section().querySelector('table, p')).toBeNull()
  },
)

test('137 BA137.2: the table is a focusable region named by the heading, with its three columns and their units', async () => {
  await open(ONE, { answer: marked([sided(600)]) })
  expect(box().getAttribute('role')).toBe('region')
  expect(box().getAttribute('tabindex')).toBe('0')
  expect(box().getAttribute('aria-labelledby')).toBe(changes()!.id)
  expect(changes()!.id).not.toBe('')
  const head = [...box().querySelectorAll('thead tr > *')]
  expect(head.map((c) => c.tagName)).toEqual(['TD', 'TH', 'TH', 'TH'])
  expect(text(head[0])).toBe('')
  expect(head.slice(1).map((c) => c.getAttribute('scope'))).toEqual([
    'col',
    'col',
    'col',
  ])
  expect(head.slice(1).map(text)).toEqual([
    `${en('speeds-prefill')} (tokens/s)`,
    `${en('speeds-generation')} (tokens/s)`,
    `${en('speeds-changes-length')} (tokens)`,
  ])
  // Each unit in its own span, which the sheet keeps whole.
  expect(head.slice(1).map((c) => text(c.querySelector('span')))).toEqual([
    '(tokens/s)',
    '(tokens/s)',
    '(tokens)',
  ])
})

test('137 BA137.3: each change is one group, newest first, opened by its hidden number, time and what changed', async () => {
  await open(ONE, {
    answer: marked([sided(100), sided(600, {}, 'version')]),
  })
  expect(groups()).toHaveLength(2)
  for (const [i, number, at, what] of [
    [0, '2', 600, en('speeds-change-version', '0.1.92')],
    [1, '1', 100, en('speeds-change-settings')],
  ] as const) {
    const first = rowsOf(groups()[i]!)[0]!
    expect(first.children).toHaveLength(1)
    const th = first.querySelector('th')!
    expect(th.getAttribute('scope')).toBe('rowgroup')
    expect(th.colSpan).toBe(4)
    const strong = th.querySelector('strong')!
    expect(strong.getAttribute('aria-hidden')).toBe('true')
    expect(text(strong)).toBe(number)
    expect(th.querySelector('time')!.getAttribute('datetime')).toBe(
      iso(startOf('24h') + at * 120),
    )
    expect(text(th)).toContain(shown(startOf('24h') + at * 120))
    expect(text(th)).toContain(what)
    // One instance: it is not named.
    expect(text(th)).not.toContain('Left')
  }
})

test('137 BA137.3: with All showing two instances a group names its instance', async () => {
  await open(ONE, {
    ...TWO_LISTED,
    answer: marked([sided(600, { instance: I2 })]),
  })
  expect(text(rowsOf(groups()[0]!)[0])).toContain(
    en('instance-name-auto', 'strata', '23624'),
  )
})

test('137 BA137.4: two marks of one time and instance are one group in both words, each side the one of the two that is not null', async () => {
  await open(ONE, {
    answer: marked([
      sided(600, { before: null }, 'settings'),
      sided(600, { after: null }, 'version'),
    ]),
  })
  expect(groups()).toHaveLength(1)
  expect(text(rowsOf(groups()[0]!)[0])).toContain(
    en('speeds-change-both', '0.1.92'),
  )
  expect(sidesOf(groups()[0]!).map((s) => s.count)).toEqual([
    en('speeds-answers', '412'),
    en('speeds-answers', (2448).toLocaleString()),
  ])
})

test('137 BA137.4: one time on two instances is two groups', async () => {
  await open(ONE, {
    ...TWO_LISTED,
    answer: marked([sided(600), sided(600, { instance: I2 }, 'version')]),
  })
  expect(groups()).toHaveLength(2)
  expect(says(en('speeds-change-both', '0.1.92'))).toBe(false)
})

test('137 BA137.5: each group has Before then After, the count grouped beside the name', async () => {
  await open(ONE, {
    answer: marked([
      sided(600, {
        before: side(12038, [1204, 127350], [41.7, 127350]),
        after: side(1, null, null),
      }),
    ]),
  })
  expect(sidesOf(groups()[0]!).map(({ name, count }) => [name, count])).toEqual(
    [
      [en('speeds-before'), en('speeds-answers', (12038).toLocaleString())],
      [en('speeds-after-growing'), en('speeds-answers-one')],
    ],
  )
})

test('137 BA137.6: only the newest change of each instance has an After still growing', async () => {
  await open(ONE, {
    ...TWO_LISTED,
    answer: marked([
      sided(100),
      sided(200, { instance: I2 }),
      sided(300),
      sided(600, { instance: I2 }),
    ]),
  })
  // Newest first: I2, I1, I2, I1.
  expect(groups().map((g) => sidesOf(g)[1]!.name)).toEqual([
    en('speeds-after-growing'),
    en('speeds-after-growing'),
    en('speeds-after'),
    en('speeds-after'),
  ])
})

test("137 BA137.7: speeds as the page writes them, one length, generation's else prefill's, whole and grouped", async () => {
  await open(ONE, {
    answer: marked([
      sided(600, {
        before: side(412, [790.2, 9000], [43.1, 40100]),
        after: side(412, [1204, 127350.4], null),
      }),
    ]),
  })
  const [before, after] = sidesOf(groups()[0]!)
  expect(before!.cells).toEqual(['790', '43.1', (40100).toLocaleString()])
  expect(after!.cells).toEqual([
    (1204).toLocaleString(),
    en('speeds-side-none'),
    (127350).toLocaleString(),
  ])
})

test('137 BA137.7: one phase without a figure says so in its own cell, muted', async () => {
  await open(ONE, {
    answer: marked([sided(600, { after: side(2448, null, [92, 61020]) })]),
  })
  const after = rowsOf(groups()[0]!)[2]!
  expect(cellsOf(after).map(text)).toEqual([
    en('speeds-side-none'),
    '92.0',
    (61020).toLocaleString(),
  ])
  expect(cellsOf(after).map(muted)).toEqual([true, false, false])
})

test('137 BA137.7: a side with neither phase is its count and one muted sentence over the three columns', async () => {
  await open(ONE, {
    answer: marked([sided(600, { after: side(7, null, null) })]),
  })
  const after = rowsOf(groups()[0]!)[2]!
  expect(sideRow(after).count).toBe(en('speeds-answers', '7'))
  expect(cellsOf(after).map((c) => [text(c), c.colSpan, muted(c)])).toEqual([
    [en('speeds-side-few'), 3, true],
  ])
})

test.each<[string, unknown]>([
  ['null', null],
  ['absent', undefined],
  ['not an object', 'x'],
  ['without a number of answers', { answers: '5', prefill: null }],
])(
  '137 BA137.7: a side %s beside a known one is Not recorded, with no count',
  async (_name, before) => {
    await open(ONE, { answer: marked([sided(600, { before })]) })
    const row = rowsOf(groups()[0]!)[1]!
    expect(sideRow(row)).toEqual({
      name: en('speeds-before'),
      count: '',
      cells: [en('speeds-side-unknown')],
    })
    const [cell] = cellsOf(row)
    expect([cell!.colSpan, muted(cell!)]).toEqual([3, true])
  },
)

test('137 BA137.7: a change with no side, among others that have, is its first row alone', async () => {
  await open(ONE, { answer: marked([mark(100, 'settings'), sided(600)]) })
  expect(groups().map((g) => rowsOf(g).length)).toEqual([3, 1])
})

test('137 BA137.8: a new answer changes the figures in place, the box keeps its focus and nothing is announced', async () => {
  const page = await open(ONE, {
    answer: marked([sided(100, { after: side(7, null, null) })]),
  })
  const region = box()
  const [group] = groups()
  region.focus()
  // A newer change comes on top: the groups are keyed by instance and time.
  page.answer = marked([sided(100), sided(600, {}, 'version')])
  await tick(120_000)
  expect(box()).toBe(region)
  expect(groups()).toHaveLength(2)
  expect(groups()[1]).toBe(group)
  expect(sidesOf(group!)[1]!.count).toBe(
    en('speeds-answers', (2448).toLocaleString()),
  )
  expect(document.activeElement).toBe(region)
  expect(section().querySelector('[role="status"], [aria-live]')).toBeNull()
  expect(strip()).toBe('')
})

test("137 BA137.9: the table's box is the last Tab stop, after each Figures", async () => {
  await open(ONE, { answer: marked([sided(600)]) })
  const stops = [
    ...main().querySelectorAll<HTMLElement>(
      'a[href], button, input, summary, [tabindex="0"]',
    ),
  ]
  expect(stops.slice(-3)).toEqual([
    chart('speeds-prefill').querySelector('summary'),
    chart('speeds-generation').querySelector('summary'),
    box(),
  ])
})

test("137 BA137.14: the axis top's unit is a span of its own, the text unchanged", async () => {
  await open(ONE)
  for (const [key, unit] of [
    ['speeds-prefill', 'tokens/s'],
    ['speeds-length', 'tokens'],
  ] as const) {
    const top = chart(key).querySelector('.node-history-axis-top')!
    expect(text(top), key).toMatch(new RegExp(`^[\\d.,]+ ${unit}$`))
    expect(text(top.querySelector('span')), key).toBe(unit)
  }
})

// ── Brief 138: .14 the live answer, .24 not recorded, .27 not running ───

test('138 SP138.14: a silent running configuration with no history is named, with its engine and instance, from the live answer, never from the routes', async () => {
  const page = await open(`#/speeds/${C2}`, {
    gatewaySpeedsList: list(),
    live: () => speedsAnswer([running({ config: C2, name: 'Silent-Model' })]),
    answer: (r) => history(r.range),
  })
  expect(h1().textContent).toBe(en('speeds-title-of', 'Silent-Model'))
  for (const words of [en('engine-name-strata'), 'Left'])
    expect(says(words), words).toBe(true)
  expect(says(en('speeds-not-offered'))).toBe(false)
  expect(liveReads(page)).toHaveLength(1)
  expect(asked(page, ROUTES)).toHaveLength(0)
})

const stopped = [{ ...instance(I1, 'Left', 23622), state: 'inactive' }]
test.each<[string, boolean, BffOptions & { live?: () => Response }]>([
  ['an active instance is in current', false, {}],
  [
    'its current is empty and its instance is accounted for elsewhere',
    true,
    { live: () => speedsAnswer([running({ config: C2, name: 'Other' })]) },
  ],
  [
    'only a stopped instance is in current',
    true,
    { instances: stopped as never },
  ],
  [
    'the instance is stopped and in no current',
    true,
    { instances: stopped as never, live: () => speedsAnswer([]) },
  ],
  ['its instance is not counted yet', false, { live: () => speedsAnswer([]) }],
  ['its instance is unread', true, { live: () => speedsAnswer([], [I1]) }],
  [
    'the list of instances failed',
    false,
    {
      instances: refusal(502, 'client-other') as never,
      live: () => speedsAnswer([]),
    },
  ],
])(
  '138 SP138.27: in the list, when %s, "not running now" is said: %s',
  async (_name, said, options) => {
    await open('#/speeds', options)
    expect(within(main()).getAllByRole('listitem')).toHaveLength(1)
    expect(says(en('speeds-not-offered'))).toBe(said)
  },
)

test('138 SP138.27: the window of a configuration says it too', async () => {
  await open(ONE, { live: () => speedsAnswer([]), instances: stopped as never })
  expect(says(en('speeds-not-offered'))).toBe(true)
})

test('138 SP138.24: the window of a configuration says which of its instances is not recorded, above the charts, no alert; the list says nothing', async () => {
  const live = () => speedsAnswer([running()], [I1, I2])
  await open(ONE, { live, instances: TWO as never })
  const found = [...main().querySelectorAll('p.notice')]
  expect(found.map(text)).toEqual([en('speeds-unread', 'Left')])
  expect(found[0]!.querySelector('svg')).not.toBeNull()
  expect(found[0]!.getAttribute('role')).toBeNull()
  expect(
    found[0]!.compareDocumentPosition(chart('speeds-prefill')) &
      Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  cleanup()
  await open('#/speeds', { live, instances: TWO as never })
  expect(main().querySelector('p.notice')).toBeNull()
  expect(says(en('speeds-unread', 'Left'))).toBe(false)
})
