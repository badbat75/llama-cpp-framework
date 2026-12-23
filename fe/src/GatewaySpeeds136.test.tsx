// Brief 136 (fe/briefs/136-speed-charts.md), slice SH8a: the live speed charts
// above the tree of the traffic window. "136 LT136.n" is the brief's criterion
// n. jsdom draws no boxes and applies no sheet: room, edges and what moves on
// screen are the UX check's (state traffic-speeds, probe speeds).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, fireEvent, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { en, reply, startAt } from './test/bff.ts'
import { declOf, rulesOf, specificity } from './test/css.ts'
import {
  all,
  CHAT,
  EMBED,
  embedder,
  frame,
  inst,
  main,
  model,
  openTraffic,
  routes,
  step,
  SWIFT,
  text,
  type Obj,
} from './test/traffic.tsx'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  Reflect.deleteProperty(document, 'visibilityState')
  localStorage.clear()
  startAt('')
})

const C1 = 'aaaaaaa1'
const C2 = 'aaaaaaa2'
const C3 = 'aaaaaaa3'
const READ = '/api/gateway/speeds?range=5m&poll=1'

/** A line of 60 places: `set` maps a place to its rate. */
const line = (set: Record<number, number> = {}) =>
  Array.from({ length: 60 }, (_, i) =>
    i in set ? { t: 1000 + i * 5, rate: set[i]!, context: null } : null,
  )
const speeds = (over: Obj = {}): Obj => ({
  config: C1,
  name: SWIFT,
  engine: 'strata',
  instances: ['0f902a3d'],
  untimed: 0,
  average: null,
  marks: [],
  prefill: line(),
  generation: line(),
  ...over,
})
const answer = (...configurations: Obj[]) =>
  reply(200, { range: '5m', step: 5, start: 1000, configurations })

const text1 = (over: Obj = {}) => inst({ config: C1, ...over })
const ONE = () => routes(model(SWIFT, [text1()]))

const open = (options: Parameters<typeof openTraffic>[0] = {}) =>
  openTraffic({ body: ONE, gatewaySpeeds: () => answer(), ...options })
type Page = Awaited<ReturnType<typeof open>>

const section = () => {
  const found = main().querySelector<HTMLElement>('section#gateway-speeds')
  expect(found, 'section#gateway-speeds').not.toBeNull()
  return found!
}
const rows = () => all('li.speed', section())
const names = () => rows().map((r) => visible(r.querySelector('p.speed-name')!))
const row = (name = SWIFT) => {
  const found = rows().find(
    (r) => visible(r.querySelector('p.speed-name')!) === name,
  )
  expect(found, `the row of ${name}`).toBeDefined()
  return found!
}
/** The words an eye sees: no visually hidden, no drawing. */
function visible(el: Element) {
  const copy = el.cloneNode(true) as Element
  copy
    .querySelectorAll('.visually-hidden, [aria-hidden="true"], svg')
    .forEach((n) => n.remove())
  return text(copy)
}
const tiles = (li = row()) => all('.speed-charts > .speed-tile', li)
const tile = (kind: 'prefill' | 'generation', li = row()) =>
  tiles(li)[kind === 'prefill' ? 0 : 1]!
const svg = (t: Element) => t.querySelector<SVGElement>('svg.metric-plot')!
const avg = (t: Element) =>
  Array.from(svg(t).querySelectorAll('path.node-history-avg'))
/** A tile's figure: its words less its label. */
const figure = (kind: 'prefill' | 'generation', li = row()) =>
  visible(tile(kind, li))
    .replace(en(`speeds-${kind}`), '')
    .trim()
const scale = (t: Element) =>
  Array.from(t.querySelectorAll('[aria-hidden="true"]'))
    .filter((e) => e.tagName.toLowerCase() !== 'svg')
    .map(text)
    .join('')
const note = () => text(section().querySelector('#gateway-speeds-note'))
const reads = (page: Page) =>
  page.bff.calls.filter((c) => c.path.startsWith('/api/gateway/speeds'))
const routeReads = (page: Page) =>
  page.bff.calls.filter((c) => c.path === '/api/gateway/routes')
const historyLink = () =>
  Array.from(main().querySelectorAll<HTMLAnchorElement>('a[href="#/speeds"]'))
function show(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}
const liveSwitch = () =>
  within(main()).getByRole('switch', { name: en('node-usage-live') })

/** Answers the reads from `now`, which a test may swap. */
function speedsOf(first: () => Response | Promise<Response>) {
  const cell = { now: first, gatewaySpeeds: () => cell.now() }
  return cell
}
const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })

const busy = () =>
  answer(
    speeds({ prefill: line({ 58: 812 }), generation: line({ 58: 41.72 }) }),
  )

// ── LT136.1: the section ────────────────────────────────────────────────

test('136 LT136.1: the section is first in the traffic column: the h2, the history link, a list named by the h2, the note', async () => {
  await open()
  const content = main().querySelector('div.traffic-content')!
  expect(content.firstElementChild).toBe(section())
  const h2 = section().querySelector('h2')!
  expect(text(h2)).toBe(en('speeds-title'))
  const list = section().querySelector('ul.speed-list')!
  expect(list.getAttribute('role')).toBe('list')
  expect(
    within(section()).getByRole('list', { name: en('speeds-title') }),
  ).toBe(list)
  const p = section().querySelector('p.muted#gateway-speeds-note')!
  expect(p.getAttribute('role')).toBeNull()
  expect(section().lastElementChild).toBe(p)
  expect(historyLink()).toHaveLength(1)
  expect(section().contains(historyLink()[0]!)).toBe(true)
})

// ── LT136.2, .3: which rows ─────────────────────────────────────────────

test('136 LT136.2: an active text instance with no point has a row with two empty frames; an embedder and an instance without config have none', async () => {
  await open({
    body: () =>
      routes(
        model(SWIFT, [text1()]),
        model(EMBED, [embedder({ config: C2 })]),
        model('No-Config', [inst({ id: '11111111' })]),
      ),
  })
  expect(names()).toEqual([SWIFT])
  expect(tiles()).toHaveLength(2)
  for (const t of tiles()) {
    expect(svg(t).querySelectorAll('path')).toHaveLength(0)
    expect(scale(t)).toBe('')
  }
  expect(figure('prefill')).toBe(en('speeds-figure-none'))
})

test('136 LT136.2: a completions-only instance has a row', async () => {
  await open({
    body: () =>
      routes(model(SWIFT, [text1({ endpoints: ['/v1/completions'] })])),
  })
  expect(names()).toEqual([SWIFT])
})

test('136 LT136.2: an instance that is not active has a row only with a point; a point of null is not one', async () => {
  const idle = () =>
    routes(
      model(SWIFT, [text1({ state: 'inactive' })]),
      model('Other', [inst({ id: '22222222', config: C2, state: 'inactive' })]),
    )
  await open({
    body: idle,
    gatewaySpeeds: () =>
      answer(
        speeds({ generation: line({ 3: 20 }) }),
        speeds({ config: C2, name: 'Other', instances: ['22222222'] }),
      ),
  })
  expect(names()).toEqual([SWIFT])
})

test('136 LT136.2, .3: a configuration the routes no longer list keeps its row, under the name the speeds answer gives', async () => {
  await open({
    gatewaySpeeds: () =>
      answer(
        speeds({ config: C2, name: 'Gone-Model', prefill: line({ 0: 100 }) }),
      ),
  })
  expect(names()).toEqual(['Gone-Model', SWIFT])
})

test('136 LT136.2, .3: two instances of one configuration under several paths are one row, its instances’ names comma separated', async () => {
  const two = [
    text1({ label: 'NemoChonk Strata' }),
    text1({ id: '5b1e09aa', port: 23624 }),
  ]
  await open({
    body: () => ({
      paths: ['/v1', '/v2'].map(
        (path) =>
          routes(model(SWIFT, two)).paths.map((p) => ({ ...p, path }))[0]!,
      ),
    }),
  })
  expect(rows()).toHaveLength(1)
  const muted = row().querySelector(':scope > p.muted')!
  expect(text(muted)).toBe(
    `NemoChonk Strata, ${en('instance-name-auto', 'strata', '23624')}`,
  )
})

test('136 LT136.2: rows go by name then id, not by activity, and two configurations with one name are two rows', async () => {
  await open({
    body: () =>
      routes(
        model('Gamma', [inst({ id: '33333333', config: C3 })]),
        model('Alpha', [
          inst({ id: '22222222', config: C2 }),
          inst({ id: '11111111', config: C1 }),
        ]),
      ),
    gatewaySpeeds: () =>
      answer(
        speeds({ config: C3, name: 'Gamma', prefill: line({ 59: 900 }) }),
        speeds({ config: C2, name: 'Alpha', prefill: line({ 59: 100 }) }),
      ),
  })
  expect(names()).toEqual(['Alpha', 'Alpha', 'Gamma'])
  expect(figure('prefill', rows()[0]!)).toBe(en('speeds-figure-none'))
  expect(figure('prefill', rows()[1]!)).toBe(en('speeds-figure', '100'))
})

// ── LT136.4, .5: the tile and its figure ────────────────────────────────

test('136 LT136.3, .4: a row holds name, instances and two tiles, Prefill first', async () => {
  await open({ gatewaySpeeds: busy })
  const li = row()
  expect(Array.from(li.children).map((c) => c.className.split(' ')[0])).toEqual(
    ['speed-name', 'muted', 'speed-charts'],
  )
  expect(text(tiles()[0]!)).toContain(en('speeds-prefill'))
  expect(text(tiles()[1]!)).toContain(en('speeds-generation'))
})

test.each<[string, Record<number, number>, string, string, boolean]>([
  ['the place before the last', { 58: 41.72 }, 'speeds-figure', '41.7', false],
  ['the last place', { 59: 41.72 }, 'speeds-figure', '41.7', false],
  ['two places back', { 57: 41.72 }, 'speeds-figure-last', '41.7', true],
  ['the first place', { 0: 1240.3 }, 'speeds-figure-last', '1,240', true],
  [
    'the newest of the last two',
    { 58: 10, 59: 20 },
    'speeds-figure',
    '20.0',
    false,
  ],
  ['a real 0', { 59: 0 }, 'speeds-figure', '0.0', false],
])(
  '136 LT136.5: a point at %s reads as its figure',
  async (_name, points, key, number, muted) => {
    await open({
      gatewaySpeeds: () => answer(speeds({ generation: line(points) })),
    })
    expect(figure('generation')).toBe(en(key, number))
    const t = tile('generation')
    const strong = t.querySelector('strong')
    if (muted)
      expect(t.querySelector('.muted:not([aria-hidden])')).not.toBeNull()
    else expect(strong?.textContent).toBe(number)
    expect(figure('prefill')).toBe(en('speeds-figure-none'))
    expect(tile('prefill').querySelector('strong')).toBeNull()
  },
)

// ── LT136.6, .7: the drawing and its scale ──────────────────────────────

test('136 LT136.6: the drawing is the node tiles’: 60 places wide, hidden from readers; a gap breaks the line and draws no 0', async () => {
  await open({
    gatewaySpeeds: () =>
      answer(
        speeds({
          prefill: line({ 0: 37.5, 1: 37.5, 20: 75, 21: 75 }),
        }),
      ),
  })
  const drawing = svg(tile('prefill'))
  expect(drawing.getAttribute('viewBox')).toBe('0 0 60 100')
  expect(drawing.getAttribute('aria-hidden')).toBe('true')
  const lines = avg(tile('prefill')).map((p) => p.getAttribute('d')!)
  expect(lines).toHaveLength(2)
  expect(lines[0]).toMatch(/^M ?0[ ,]50\b/)
  expect(lines[1]).toMatch(/^M ?20[ ,]0\b/)
  expect(svg(tile('generation')).querySelectorAll('path')).toHaveLength(0)
  expect(scale(tile('generation'))).toBe('')
})

test('136 LT136.6: a real 0 is a line on the bottom', async () => {
  await open({
    gatewaySpeeds: () => answer(speeds({ generation: line({ 10: 0 }) })),
  })
  expect(avg(tile('generation'))).toHaveLength(1)
  expect(avg(tile('generation'))[0]!.getAttribute('d')).toMatch(
    /^M ?10[ ,]100\b/,
  )
})

test.each<[number, string]>([
  [61.6, '75'],
  [812, '1,000'],
  [1240, '1,500'],
  [1500, '1,500'],
  [2, '10'],
  [75.1, '100'],
  [101, '150'],
])(
  '136 LT136.7: a highest point of %s is scaled to %s, written and hidden from readers',
  async (value, top) => {
    await open({
      gatewaySpeeds: () =>
        answer(speeds({ generation: line({ 4: value, 5: 1 }) })),
    })
    expect(scale(tile('generation'))).toBe(`0\u2013${top}`)
  },
)

// ── LT136.8, .9: the links ──────────────────────────────────────────────

test('136 LT136.8: a configuration’s name is a window link to its history, its words naming the instances; no figure is in it', async () => {
  await open({
    body: () => routes(model(SWIFT, [text1({ label: 'NemoChonk Strata' })])),
    gatewaySpeeds: busy,
  })
  const links = Array.from(row().querySelectorAll('a'))
  expect(links).toHaveLength(1)
  const a = links[0]!
  expect(row().querySelector('p.speed-name')!.contains(a)).toBe(true)
  expect(a.getAttribute('href')).toBe(`#/speeds/${C1}`)
  expect(a.getAttribute('target')).toBe(`private-ai-speeds-${C1}`)
  expect(text(a)).toBe(
    `${SWIFT} ${en('speeds-history-of', 'NemoChonk Strata')} ${en('logs-opens-window')}`,
  )
  const openSpy = vi.spyOn(window, 'open').mockReturnValue(window)
  vi.spyOn(window, 'focus').mockImplementation(() => undefined)
  fireEvent.click(a)
  expect(openSpy).toHaveBeenCalledWith(
    `#/speeds/${C1}`,
    `private-ai-speeds-${C1}`,
    'popup,width=960,height=860',
  )
})

test('136 LT136.9: Speed history is a window link to #/speeds', async () => {
  await open()
  const a = historyLink()[0]!
  expect(a, 'the link').toBeDefined()
  expect(a.getAttribute('target')).toBe('private-ai-speeds')
  expect(text(a)).toBe(`${en('speeds-history')} ${en('logs-opens-window')}`)
})

test.each<[string, Parameters<typeof openTraffic>[0]]>([
  [
    'off',
    {
      gatewayRoutes: refusal(503, 'gateway-unreachable'),
      gatewayEnabled: () =>
        reply(200, { installed: true, enabled: false, state: 'inactive' }),
    },
  ],
  ['with no model', { body: () => routes() }],
  ['unreachable', { gatewayRoutes: refusal(503, 'gateway-unreachable') }],
])(
  '136 LT136.9: with the gateway %s, no section, and the history link stands under the message',
  async (_name, options) => {
    await open(options)
    expect(main().querySelector('#gateway-speeds')).toBeNull()
    const links = historyLink()
    expect(links).toHaveLength(1)
    const message = main().querySelector('#gateway-routes-message')!
    expect(
      message.compareDocumentPosition(links[0]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
    expect(text(message)).not.toContain(en('speeds-history'))
  },
)

test('136 LT136.9: while loading there is no link; not installed, none either; with a tree there is one', async () => {
  await open({ gatewayRoutes: () => new Promise<Response>(() => undefined) })
  expect(historyLink()).toHaveLength(0)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({ gatewayRoutes: refusal(422, 'gateway-not-installed') })
  expect(historyLink()).toHaveLength(0)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open()
  expect(historyLink()).toHaveLength(1)
})

// ── LT136.10: the reads ─────────────────────────────────────────────────

test('136 LT136.10: one read at arrival and one with each read of the routes, to the one address', async () => {
  const page = await open()
  expect(reads(page).map((c) => c.path)).toEqual([READ])
  await step(5000)
  await step(5000)
  expect(routeReads(page)).toHaveLength(3)
  expect(reads(page).map((c) => c.path)).toEqual([READ, READ, READ])
})

test('136 LT136.10: a speeds read not answered is not doubled, and the routes go on without it', async () => {
  const page = await open({
    gatewaySpeeds: () => new Promise<Response>(() => undefined),
  })
  await step(10_000)
  expect(routeReads(page).length).toBeGreaterThanOrEqual(3)
  expect(reads(page)).toHaveLength(1)
  expect(main().querySelector('.gateway-tree')).not.toBeNull()
  // Until the first answer the rows the routes give show empty frames.
  expect(tiles()).toHaveLength(2)
  expect(figure('prefill')).toBe('')
  expect(svg(tile('prefill')).querySelectorAll('path')).toHaveLength(0)
})

test('136 LT136.10: Live updates Off ends the reads; the drawings stay and the figures go; On reads at once', async () => {
  const page = await open({ gatewaySpeeds: busy })
  const before = avg(tile('generation'))[0]!.getAttribute('d')
  fireEvent.click(liveSwitch())
  await step(20_000)
  expect(reads(page)).toHaveLength(1)
  expect(avg(tile('generation'))[0]!.getAttribute('d')).toBe(before)
  expect(figure('generation')).toBe('')
  fireEvent.click(liveSwitch())
  await step(250)
  expect(reads(page)).toHaveLength(2)
  expect(figure('generation')).toBe(en('speeds-figure', '41.7'))
})

test('136 LT136.10: nothing is read while the window is hidden; seen again, one read at once', async () => {
  const page = await open()
  expect(reads(page)).toHaveLength(1)
  show('hidden')
  await step(30_000)
  expect(reads(page)).toHaveLength(1)
  show('visible')
  await step(250)
  expect(reads(page)).toHaveLength(2)
})

test('136 LT136.10: when the session ends the drawings stay, the figures go, and nothing more is read', async () => {
  let over = false
  const page = await open({
    body: ONE,
    gatewayRoutes: () =>
      over ? refusal(401, 'session-required')() : reply(200, ONE()),
    gatewaySpeeds: busy,
  })
  over = true
  await step(5000)
  const sent = reads(page).length
  expect(avg(tile('generation'))).toHaveLength(1)
  expect(figure('generation')).toBe('')
  await step(20_000)
  expect(reads(page)).toHaveLength(sent)
})

test('136 LT136.10: an answer replaces no element, moves no focus and says nothing', async () => {
  const cell = speedsOf(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  const li = row()
  const drawing = svg(tile('generation'))
  const a = li.querySelector('a')!
  a.focus()
  cell.now = () => answer(speeds({ generation: line({ 57: 41.72, 58: 50 }) }))
  await step(5000)
  expect(figure('generation')).toBe(en('speeds-figure', '50.0'))
  expect(row()).toBe(li)
  expect(svg(tile('generation'))).toBe(drawing)
  expect(document.activeElement).toBe(a)
  expect(text(main().querySelector('#gateway-routes-status'))).toBe('')
})

test('136 LT136.8: when the row with the focus leaves, the focus goes to the h1', async () => {
  const cell = speedsOf(() =>
    answer(
      speeds({ config: C2, name: 'Gone-Model', prefill: line({ 0: 100 }) }),
    ),
  )
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  row('Gone-Model').querySelector('a')!.focus()
  cell.now = () => answer()
  await step(5000)
  expect(names()).toEqual([SWIFT])
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

// ── LT136.11: the note and what fails ───────────────────────────────────

test('136 LT136.11: a good answer: speeds-live-note', async () => {
  await open()
  expect(note()).toBe(en('speeds-live-note'))
})

test('136 LT136.11: a good answer and no row: speeds-live-none and no list', async () => {
  await open({
    body: () => routes(model(EMBED, [embedder({ config: C2 })])),
  })
  expect(note()).toBe(en('speeds-live-none'))
  expect(section().querySelector('ul')).toBeNull()
})

test('136 LT136.11: an older gateway: its sentence, no list, asked again no sooner than 30 s later', async () => {
  const page = await open({
    gatewaySpeeds: refusal(422, 'gateway-traffic-unsupported'),
  })
  expect(note()).toBe(en('speeds-live-unsupported'))
  expect(section().querySelector('ul')).toBeNull()
  expect(main().querySelector('.gateway-tree')).not.toBeNull()
  await step(25_000)
  expect(reads(page)).toHaveLength(1)
  await step(10_000)
  expect(reads(page)).toHaveLength(2)
})

test.each<[string, () => Response | Promise<Response>]>([
  ['a 502', refusal(502, 'client-other')],
  ['a 503', refusal(503, 'gateway-unreachable')],
  [
    'a bff without the route (404, empty)',
    () => new Response(null, { status: 404 }),
  ],
  ['a network failure', () => Promise.reject(new TypeError('down'))],
  ['a body that is not json', () => reply(200, 'not json')],
  ['a body of another shape', () => reply(200, { configurations: 'x' })],
])(
  '136 LT136.11: %s at arrival: speeds-live-failed, empty frames, no figures, the tree as before',
  async (_name, fail) => {
    const page = await open({ gatewaySpeeds: fail })
    // A stream that is up: the strip is empty, the fault is the speeds' own.
    await page.send(frame())
    expect(text(main().querySelector('#gateway-traffic-note'))).toBe('')
    expect(note()).toBe(en('speeds-live-failed'))
    expect(tiles()).toHaveLength(2)
    expect(figure('prefill')).toBe('')
    expect(figure('generation')).toBe('')
    expect(svg(tile('prefill')).querySelectorAll('path')).toHaveLength(0)
    expect(main().querySelector('.gateway-tree')).not.toBeNull()
    expect(text(main().querySelector('#gateway-traffic-note'))).toBe('')
  },
)

test('136 LT136.11: a later failure keeps the last drawing with no figure; a good answer brings both back', async () => {
  const cell = speedsOf(busy)
  const page = await open({ gatewaySpeeds: cell.gatewaySpeeds })
  await page.send(frame())
  const before = avg(tile('generation'))[0]!.getAttribute('d')
  cell.now = refusal(502, 'client-other')
  await step(5000)
  // The stream is up: the speeds' own fault, the strip says nothing.
  expect(text(main().querySelector('#gateway-traffic-note'))).toBe('')
  expect(note()).toBe(en('speeds-live-failed'))
  expect(avg(tile('generation'))[0]!.getAttribute('d')).toBe(before)
  expect(figure('generation')).toBe('')
  cell.now = busy
  await step(5000)
  expect(note()).toBe(en('speeds-live-note'))
  expect(figure('generation')).toBe(en('speeds-figure', '41.7'))
})

test('136 LT136.11: with the strip already saying the routes failed, the note stays as it was', async () => {
  let down = false
  await open({
    gatewayRoutes: () =>
      down ? refusal(502, 'client-other')() : reply(200, ONE()),
    gatewaySpeeds: () => (down ? refusal(502, 'client-other')() : busy()),
  })
  down = true
  await step(5000)
  expect(text(main().querySelector('#gateway-traffic-note'))).not.toBe('')
  expect(note()).toBe(en('speeds-live-note'))
})

test('136 LT136.11: with the strip saying the stream’s fault, a failed speeds read leaves the note as it was', async () => {
  const cell = speedsOf(busy)
  await open({
    gatewayTraffic: refusal(429, 'gateway-traffic-full'),
    gatewaySpeeds: cell.gatewaySpeeds,
  })
  expect(text(main().querySelector('#gateway-traffic-note'))).toBe(
    en('api-gateway-traffic-full'),
  )
  expect(note()).toBe(en('speeds-live-note'))
  cell.now = refusal(502, 'client-other')
  await step(5000)
  expect(note()).toBe(en('speeds-live-note'))
})

test('136 LT136.11: 401 to the speeds read alone ends the session as the routes’ does', async () => {
  await open({ gatewaySpeeds: refusal(401, 'session-required') })
  expect(text(main().querySelector('#gateway-traffic-note'))).toBe(
    en('gateway-traffic-session-ended'),
  )
})

test('136 LT136.11: 422 gateway-not-installed to the speeds read alone says the gateway is not installed', async () => {
  await open({ gatewaySpeeds: refusal(422, 'gateway-not-installed') })
  expect(text(main())).toContain(en('gateway-traffic-not-installed'))
})

test('136 LT136.11: 403 to the speeds read alone shows the sign-in page', async () => {
  await open({
    gatewaySpeeds: refusal(403, 'session-not-administrator'),
  })
  expect(text(document.body)).toContain(en('session-revoked'))
})

test('136 LT136.6: a rate that is no number draws nothing and writes none', async () => {
  await open({
    gatewaySpeeds: () =>
      answer(
        speeds({
          prefill: line().map((p, i) =>
            i === 59 ? { t: 1295, rate: 'fast', context: null } : p,
          ),
        }),
      ),
  })
  expect(text(section())).not.toMatch(/NaN|fast|undefined/)
  expect(svg(tile('prefill')).querySelectorAll('path')).toHaveLength(0)
})

// ── LT136.12: layout; folding ───────────────────────────────────────────

test('136 LT136.12: the section is its own query container; 17.5rem beside the charts from 45rem; the charts wrap under 8rem; a tile under 18rem gives the figure a line of its own', () => {
  const rules = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  const some = (match: RegExp, prop: string, value: string, inAt = false) =>
    rules.some(
      (r) =>
        r.inAt === inAt &&
        match.test(r.selector) &&
        declOf(r.body, prop) === value,
    )
  expect(
    some(
      /#gateway-speeds\b|\.gateway-speeds\b/,
      'container-type',
      'inline-size',
    ),
  ).toBe(true)
  expect(
    some(
      /\.speed(?![-\w])/,
      'grid-template-columns',
      '17.5rem minmax(0, 1fr)',
      true,
    ),
  ).toBe(true)
  expect(
    some(
      /\.speed-charts\b/,
      'grid-template-columns',
      'repeat(auto-fit, minmax(min(100%, 8rem), 1fr))',
    ),
  ).toBe(true)
  // The sheet's text: rulesOf drops an at-rule's own condition.
  const sheet = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  expect(sheet).toMatch(
    /@container \(width < 18rem\) \{\s*\.speed-tile[^@]*?flex-basis: 100%/,
  )
  expect(sheet).not.toContain('@container (width < 21rem)')
})

/** The winning top-level declaration on `el` among `props`, by specificity
 *  then order. */
function declared(el: Element, props: string[]) {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  let best: { rank: number; value: string } | undefined
  for (const r of rulesOf(css)) {
    if (r.inAt) continue
    for (const part of r.selector.split(/,(?![^(]*\))/)) {
      let hit: boolean
      try {
        hit = el.matches(part.trim())
      } catch {
        continue
      }
      const value = props
        .map((p) => declOf(r.body, p))
        .find((v) => v !== undefined)
      if (!hit || value === undefined) continue
      const [a, b, c] = specificity(part.trim())
      const rank = a! * 10000 + b! * 100 + c!
      if (best === undefined || rank >= best.rank) best = { rank, value }
    }
  }
  return best?.value
}
/** The font size `el` is drawn in: its own or its nearest ancestor's up to the
 *  row. */
function fontSize(el: Element): string | undefined {
  const own = declared(el, ['font-size'])
  if (own !== undefined || el.matches('li.speed')) return own
  return fontSize(el.parentElement!)
}

test('136 LT136.3, .4: the name, the instances and each tile’s line are in --fs-sm', async () => {
  await open({ gatewaySpeeds: busy })
  const li = row()
  const parts = {
    name: li.querySelector('p.speed-name a')!,
    instances: li.querySelector(':scope > p.muted')!,
    label: tile('prefill').querySelector('p > :first-child')!,
    figure: tile('prefill').querySelector('strong')!,
    scale: tile('prefill').querySelector('[aria-hidden="true"]:not(svg)')!,
  }
  for (const [what, el] of Object.entries(parts))
    expect(fontSize(el), what).toBe('var(--fs-sm)')
})

/** The note's top margin, from `margin-top` or the shorthand's first value. */
function above(el: Element) {
  const value = declared(el, ['margin-top', 'margin']) ?? '0'
  return value.split(/\s+/)[0]
}

test('136 LT136.12: --space-2 between the list and the note, and none above a note without a list', async () => {
  await open()
  const noteEl = () => section().querySelector('#gateway-speeds-note')!
  const list = section().querySelector('ul.speed-list')!
  expect(
    [above(noteEl()), declared(list, ['margin-bottom']) ?? '0'].filter(
      (v) => v !== '0',
    ),
  ).toEqual(['var(--space-2)'])
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({
    body: () => routes(model(EMBED, [embedder({ config: C2 })])),
  })
  expect(section().querySelector('ul')).toBeNull()
  expect(above(noteEl())).toBe('0')
})

test('136 LT136.1, .12: Collapse all folds the tree and leaves the charts', async () => {
  await open()
  fireEvent.click(main().querySelector('#gateway-traffic-fold')!)
  await step(250)
  expect(all('li.gateway-leaf')).toHaveLength(0)
  expect(rows()).toHaveLength(1)
  expect(tiles()).toHaveLength(2)
})

test('136 LT136.12: in the box Tab goes Speed history, each configuration, then the tree', async () => {
  await open({
    body: () =>
      routes(
        model('Beta', [
          inst({ id: '22222222', config: C2, endpoints: [CHAT] }),
        ]),
        model('Alpha', [
          inst({ id: '11111111', config: C1, endpoints: [CHAT] }),
        ]),
      ),
  })
  const stops = all(
    'a[href], button:not([disabled]), input:not([disabled]), [tabindex]:not([tabindex="-1"])',
    main().querySelector('#gateway-routes')!,
  )
  expect(stops.slice(0, 3).map((e) => e.getAttribute('href'))).toEqual([
    '#/speeds',
    `#/speeds/${C1}`,
    `#/speeds/${C2}`,
  ])
  expect(stops[3]!.tagName).toBe('BUTTON')
})
