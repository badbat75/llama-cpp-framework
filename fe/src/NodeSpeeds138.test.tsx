// Brief 138 (fe/briefs/138-speeds-placement.md), slices PL2 and SH11g on the
// node page: the live speeds, moved from the traffic window with brief 136's
// rows ("136 LT136.n" tests came from GatewaySpeeds136.test.tsx). "138
// SP138.n" is the brief's criterion n. jsdom draws no boxes and applies no
// sheet: room, edges and what moves on screen are the UX check's (states
// node-speeds*).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  METRICS,
  navigate,
  NODE,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { declOf, rulesOf, specificity } from './test/css.ts'
import { signIn } from './test/logWindow.ts'
import {
  answer,
  C1,
  C2,
  C3,
  figure,
  hasSection,
  historyLinks,
  I1,
  I2,
  instance,
  line,
  liveSwitch,
  names,
  note,
  paths,
  refusal,
  row,
  rows,
  scale,
  section,
  show,
  speeds,
  svg,
  SWIFT,
  tile,
  tiles,
} from './test/speeds.ts'
import {
  all,
  main,
  openTraffic,
  settle,
  step,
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

const READ = '/api/gateway/speeds?range=5m&poll=1'
const busy = () =>
  answer([
    speeds({ prefill: line({ 58: 812 }), generation: line({ 58: 41.72 }) }),
  ])

type Options = BffOptions & { list?: Obj[] }
async function open({ list = [instance(I1)], ...options }: Options = {}) {
  const bff = fakeBff({
    node: NODE,
    instances: list as never,
    gatewaySpeeds: () => answer([speeds()]),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  const before = bff.to('GET', '/api/instances').length
  navigate('#/node')
  for (let n = 0; n < 5; n++) await settle()
  return { bff, before }
}
type Page = Awaited<ReturnType<typeof open>>
const reads = (page: Page) =>
  page.bff.calls.filter((c) => c.path.startsWith('/api/gateway/speeds'))
const metricReads = (page: Page) => page.bff.to('GET', '/api/node/metrics')
const listReads = (page: Page) =>
  page.bff.to('GET', '/api/instances').length - page.before
const h2s = () => all('h2').map((h) => text(h))
const follows = (a: Element, b: Element) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
const liveRow = () => all('div.usage-updated')

/** Answers the reads from `now`, which a test may swap. */
function swappable(first: () => Response | Promise<Response>) {
  const cell = { now: first, gatewaySpeeds: () => cell.now() }
  return cell
}

// ── SP138.5, .6: the place and the section ──────────────────────────────

test('138 SP138.5: host list, the live row, Speeds, System, GPUs, the account, Engines; the row is outside both sections', async () => {
  await open()
  expect(h2s()).toEqual([
    en('speeds-title'),
    en('node-usage-title'),
    en('node-gpus'),
    en('hf-title'),
    en('node-engines'),
  ])
  expect(liveRow()).toHaveLength(1)
  const live = liveRow()[0]!
  expect(follows(main().querySelector('dl.assets')!, live)).toBe(true)
  expect(follows(live, section())).toBe(true)
  expect(live.closest('section')).toBeNull()
  expect(live.contains(liveSwitch())).toBe(true)
  expect(live.querySelector('time')!.getAttribute('datetime')).toBe(
    METRICS.readAt,
  )
})

test.each<[string, BffOptions]>([
  ['no sample yet', { metrics: { ...METRICS, readAt: null } }],
  ['a failed first read', { metrics: refusal(502, 'client-other') }],
])(
  '138 SP138.5: with %s the live row is the Switch alone',
  async (_name, options) => {
    await open(options)
    expect(liveRow()).toHaveLength(1)
    expect(liveRow()[0]!.contains(liveSwitch())).toBe(true)
    expect(liveRow()[0]!.querySelector('time')).toBeNull()
    expect(hasSection()).toBe(true)
  },
)

test('138 SP138.10: with the metrics unavailable there is no Speeds section and no live row; System says it once', async () => {
  await open({ metrics: refusal(503, 'metrics-unavailable') })
  expect(hasSection()).toBe(false)
  expect(within(main()).queryByRole('switch')).toBeNull()
  expect(text(main())).toContain(en('node-usage-unavailable'))
  expect(text(main())).not.toContain(en('speeds-unavailable'))
  // Positive control: the section is there with the observer up.
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open()
  expect(hasSection()).toBe(true)
})

test('138 SP138.6: with the gateway not installed, the h2, the history link on its line, a list named by the h2 and the note', async () => {
  await open({
    navGateway: reply(200, { installed: false }),
    gatewayEnabled: () => reply(200, { installed: false }),
  })
  const h2 = section().querySelector('h2')!
  expect(historyLinks()).toHaveLength(1)
  expect(historyLinks()[0]!.parentElement).toBe(h2.parentElement)
  expect(historyLinks()[0]!.getAttribute('target')).toBe('private-ai-speeds')
  expect(
    within(section()).getByRole('list', { name: en('speeds-title') }),
  ).toBe(section().querySelector('ul.speed-list'))
  expect(note()).toBe(en('speeds-live-note'))
  expect(
    section().querySelector(':scope > p.muted')!.getAttribute('role'),
  ).toBe(null)
  expect(text(section())).not.toContain('gateway')
})

// ── SP138.7: which rows ─────────────────────────────────────────────────

test('138 SP138.7: a silent text configuration of an active instance has a row with two empty frames', async () => {
  await open()
  expect(names()).toEqual([SWIFT])
  expect(tiles()).toHaveLength(2)
  for (const t of tiles()) {
    expect(svg(t).querySelectorAll('path')).toHaveLength(0)
    expect(scale(t)).toBe('')
  }
  expect(figure('prefill')).toBe(en('speeds-figure-none'))
  expect(figure('generation')).toBe(en('speeds-figure-none'))
})

test.each<[string, Obj, string]>([
  ['its instance stopped', {}, 'inactive'],
  ['use embedding', { use: 'embedding' }, 'active'],
  ['use rerank', { use: 'rerank' }, 'active'],
  ['no use said', { use: null }, 'active'],
  ['no use field', { use: undefined }, 'active'],
  ['current empty', { current: [] }, 'active'],
  ['no current field', { current: undefined }, 'active'],
])(
  '138 SP138.7: a silent configuration with %s has no row',
  async (_name, over, state) => {
    await open({
      list: [instance(I1, { state })],
      gatewaySpeeds: () =>
        answer([
          speeds(over),
          speeds({ config: C2, name: 'Other', prefill: line({ 0: 100 }) }),
        ]),
    })
    expect(names()).toEqual(['Other'])
  },
)

test('138 SP138.7: with a point a row stands whatever its use and state', async () => {
  await open({
    list: [instance(I1, { state: 'inactive' })],
    gatewaySpeeds: () =>
      answer([
        speeds({ use: 'embedding', current: [], prefill: line({ 3: 20 }) }),
      ]),
  })
  expect(names()).toEqual([SWIFT])
})

test('138 SP138.7: the muted line and the link words name the instances by instanceName, an unlisted one by its id; the row name is a window link', async () => {
  await open({
    list: [instance(I1, { label: null, port: 23624 })],
    gatewaySpeeds: () => answer([speeds({ instances: [I1, 'dead0001'] })]),
  })
  const said = `${en('instance-name-auto', 'strata', '23624')}, dead0001`
  expect(text(row().querySelector(':scope > p.muted'))).toBe(said)
  const links = row().querySelectorAll('a')
  expect(links).toHaveLength(1)
  const a = links[0]!
  expect(a.getAttribute('href')).toBe(`#/speeds/${C1}`)
  expect(a.getAttribute('target')).toBe(`private-ai-speeds-${C1}`)
  expect(text(a)).toBe(
    `${SWIFT} ${en('speeds-history-of', said)} ${en('logs-opens-window')}`,
  )
})

test('136 LT136.2: rows go by name then id, not by activity, and two configurations with one name are two rows', async () => {
  await open({
    gatewaySpeeds: () =>
      answer([
        speeds({ config: C3, name: 'Gamma', prefill: line({ 59: 900 }) }),
        speeds({ config: C2, name: 'Alpha', prefill: line({ 59: 100 }) }),
        speeds({ config: C1, name: 'Alpha' }),
      ]),
  })
  expect(names()).toEqual(['Alpha', 'Alpha', 'Gamma'])
  expect(figure('prefill', rows()[0]!)).toBe(en('speeds-figure-none'))
  expect(figure('prefill', rows()[1]!)).toBe(en('speeds-figure', '100'))
})

// ── 136 LT136.5 to .7: figures, drawing, scale ──────────────────────────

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
      gatewaySpeeds: () => answer([speeds({ generation: line(points) })]),
    })
    expect(figure('generation')).toBe(en(key, number))
    const t = tile('generation')
    if (muted)
      expect(t.querySelector('.muted:not([aria-hidden])')).not.toBeNull()
    else expect(t.querySelector('strong')?.textContent).toBe(number)
    expect(figure('prefill')).toBe(en('speeds-figure-none'))
  },
)

test('136 LT136.6: the drawing is 60 places wide, hidden from readers; a gap breaks the line, a real 0 is on the bottom', async () => {
  await open({
    gatewaySpeeds: () =>
      answer([
        speeds({
          prefill: line({ 0: 37.5, 1: 37.5, 20: 75, 21: 75 }),
          generation: line({ 10: 0 }),
        }),
      ]),
  })
  const drawing = svg(tile('prefill'))
  expect(drawing.getAttribute('viewBox')).toBe('0 0 60 100')
  expect(drawing.getAttribute('aria-hidden')).toBe('true')
  const lines = paths(tile('prefill')).map((p) => p.getAttribute('d')!)
  expect(lines).toHaveLength(2)
  expect(lines[0]).toMatch(/^M ?0[ ,]50\b/)
  expect(lines[1]).toMatch(/^M ?20[ ,]0\b/)
  expect(paths(tile('generation'))[0]!.getAttribute('d')).toMatch(
    /^M ?10[ ,]100\b/,
  )
})

test('136 LT136.6: a rate that is no number draws nothing and writes none', async () => {
  await open({
    gatewaySpeeds: () =>
      answer([
        speeds({
          prefill: line().map((p, i) =>
            i === 59 ? { t: 1295, rate: 'fast', context: null } : p,
          ),
        }),
      ]),
  })
  expect(text(section())).not.toMatch(/NaN|fast|undefined/)
  expect(svg(tile('prefill')).querySelectorAll('path')).toHaveLength(0)
})

test.each<[number, string]>([
  [61.6, '75'],
  [812, '1,000'],
  [1240, '1,500'],
  [1500, '1,500'],
  [2, '10'],
  [75.1, '100'],
  [101, '150'],
])('136 LT136.7: a highest point of %s is scaled to %s', async (value, top) => {
  await open({
    gatewaySpeeds: () =>
      answer([speeds({ generation: line({ 4: value, 5: 1 }) })]),
  })
  expect(scale(tile('generation'))).toBe(`0\u2013${top}`)
})

// ── SP138.8, .9: the reads ──────────────────────────────────────────────

test('138 SP138.8: the speeds and the list go out with every read of the metrics, at arrival and on each tick', async () => {
  const page = await open()
  expect(reads(page).map((c) => c.path)).toEqual([READ])
  expect(listReads(page)).toBe(1)
  await step(5000)
  await step(5000)
  expect(metricReads(page)).toHaveLength(3)
  expect(reads(page).map((c) => c.path)).toEqual([READ, READ, READ])
  expect(listReads(page)).toBe(3)
})

test('138 SP138.8: one tick, armed once all have answered: a held speeds read holds the next metrics read', async () => {
  let held: ReturnType<typeof deferred> | null = null
  const page = await open({
    gatewaySpeeds: () => (held ? held.promise : answer([speeds()])),
  })
  held = deferred()
  await step(5000)
  expect(reads(page)).toHaveLength(2)
  await step(12_000)
  expect(metricReads(page)).toHaveLength(2)
  const gate = held
  held = null
  await act(async () => gate.resolve(answer([speeds()])))
  await settle()
  await step(5000)
  expect(metricReads(page)).toHaveLength(3)
  expect(reads(page)).toHaveLength(3)
})

test('138 SP138.8: Read again reads the speeds and the list too', async () => {
  const page = await open()
  fireEvent.click(
    within(main()).getByRole('button', { name: en('read-again') }),
  )
  await settle()
  expect(reads(page)).toHaveLength(2)
  expect(listReads(page)).toBe(2)
})

test('138 SP138.9: the skeleton holds for the first speeds answer, good or failed', async () => {
  for (const [first, after] of [
    [answer([speeds()]), 'speeds-live-note'],
    [refusal(502, 'client-other')(), 'speeds-live-failed'],
  ] as const) {
    const gate = deferred()
    await open({ gatewaySpeeds: () => gate.promise })
    expect(main().querySelector('dl.assets')).toBeNull()
    expect(text(main())).toContain(en('node-loading'))
    await act(async () => gate.resolve(first))
    await settle()
    expect(main().querySelector('dl.assets')).not.toBeNull()
    expect(note()).toBe(en(after))
    cleanup()
    vi.useRealTimers()
    startAt('#/')
  }
})

// ── SP138.10: the note and what fails ───────────────────────────────────

test('138 SP138.10: a good answer and no row: speeds-live-none and no list', async () => {
  await open({ gatewaySpeeds: () => answer([]) })
  expect(note()).toBe(en('speeds-live-none'))
  expect(section().querySelector('ul')).toBeNull()
})

test('138 SP138.10: 503 metrics-unavailable from the speeds alone: speeds-unavailable, no list, no link, asked again by the ticks', async () => {
  const cell = swappable(refusal(503, 'metrics-unavailable'))
  const page = await open({ gatewaySpeeds: cell.gatewaySpeeds })
  expect(note()).toBe(en('speeds-unavailable'))
  expect(section().querySelector('ul')).toBeNull()
  expect(historyLinks()).toHaveLength(0)
  cell.now = busy
  await step(5000)
  expect(reads(page)).toHaveLength(2)
  expect(note()).toBe(en('speeds-live-note'))
  expect(historyLinks()).toHaveLength(1)
})

test.each<[string, () => Response | Promise<Response>]>([
  ['a 502', refusal(502, 'client-other')],
  ['an older web service’s 422', refusal(422, 'gateway-traffic-unsupported')],
  ['a network failure', () => Promise.reject(new TypeError('down'))],
  ['a body of another shape', () => reply(200, { configurations: 'x' })],
])(
  '138 SP138.10: %s at arrival: speeds-live-failed, no rows, the link; asked again at the next tick',
  async (_name, fail) => {
    const page = await open({ gatewaySpeeds: fail })
    expect(note()).toBe(en('speeds-live-failed'))
    expect(rows()).toHaveLength(0)
    expect(historyLinks()).toHaveLength(1)
    await step(5000)
    expect(reads(page)).toHaveLength(2)
  },
)

test('138 SP138.10: a later failure keeps the last drawing with no figure; a good answer brings both back', async () => {
  const cell = swappable(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  const before = paths(tile('generation'))[0]!.getAttribute('d')
  cell.now = refusal(502, 'client-other')
  await step(5000)
  expect(note()).toBe(en('speeds-live-failed'))
  expect(paths(tile('generation'))[0]!.getAttribute('d')).toBe(before)
  expect(figure('generation')).toBe('')
  cell.now = busy
  await step(5000)
  expect(figure('generation')).toBe(en('speeds-figure', '41.7'))
})

test.each([
  ['401', refusal(401, 'session-required'), 'signin-session-ended'],
  ['403', refusal(403, 'session-not-administrator'), 'session-revoked'],
])(
  '138 SP138.10: %s to the speeds read alone ends the session',
  async (_name, fail, notice) => {
    await open({ gatewaySpeeds: fail })
    expect(text(document.body)).toContain(en(notice))
    expect(document.querySelector('input[type="password"]')).not.toBeNull()
  },
)

test('138 SP138.10: the node’s own read failed at arrival: no Speeds section', async () => {
  await open({ node: () => reply(502, { key: 'client-other', args: [] }) })
  expect(hasSection()).toBe(false)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open()
  expect(hasSection()).toBe(true)
})

// ── SP138.11, .12: Off, hidden, the session's end ───────────────────────

test('138 SP138.11: Off stops the speeds read; drawings and figures stay; On reads at once', async () => {
  const page = await open({ gatewaySpeeds: busy })
  fireEvent.click(liveSwitch())
  await step(20_000)
  expect(reads(page)).toHaveLength(1)
  expect(paths(tile('generation'))).toHaveLength(1)
  expect(figure('generation')).toBe(en('speeds-figure', '41.7'))
  fireEvent.click(liveSwitch())
  await step(250)
  expect(reads(page)).toHaveLength(2)
})

test('138 SP138.12: hidden, nothing is read; seen again, one read at once', async () => {
  const page = await open()
  show('hidden')
  await step(30_000)
  expect(reads(page)).toHaveLength(1)
  show('visible')
  await step(250)
  expect(reads(page)).toHaveLength(2)
})

test('138 SP138.12: a 401 to a tick takes the whole page; after the sign-in the same page reads the speeds again', async () => {
  const cell = swappable(busy)
  const page = await open({ gatewaySpeeds: cell.gatewaySpeeds })
  expect(rows()).toHaveLength(1)
  cell.now = refusal(401, 'session-required')
  await step(5000)
  expect(all('li.speed')).toHaveLength(0)
  expect(text(document.body)).toContain(en('signin-session-ended'))
  const sent = reads(page).length
  await step(20_000)
  expect(reads(page)).toHaveLength(sent)
  cell.now = busy
  signIn(main())
  for (let n = 0; n < 8; n++) await settle()
  expect(window.location.hash).toBe('#/node')
  expect(paths(tile('generation'))).toHaveLength(1)
})

// ── SP138.15: Tab, copy, what an answer does ────────────────────────────

test('138 SP138.15: Tab goes Read again and Copy this page, Live updates, Speed history, each row, then System’s tiles', async () => {
  await open({
    gatewaySpeeds: () =>
      answer([speeds({ config: C2, name: 'Beta' }), speeds({ name: 'Alpha' })]),
  })
  const stops = all(
    'a[href], button:not([disabled]), input:not([disabled]), summary, [tabindex="0"]',
  )
  expect(stops.slice(2, 6)).toEqual([
    liveSwitch(),
    historyLinks()[0],
    row('Alpha').querySelector('a'),
    row('Beta').querySelector('a'),
  ])
  expect(stops.slice(0, 2).map((e) => e.tagName)).toEqual(['BUTTON', 'BUTTON'])
  expect(stops[6]!.closest('.metric')).not.toBeNull()
})

test('138 SP138.15: Copy this page takes the names and figures and leaves out the note', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  await open({ gatewaySpeeds: busy })
  fireEvent.click(within(main()).getByRole('button', { name: en('page-copy') }))
  await settle()
  const copied = writeText.mock.calls[0]![0]
  expect(copied).toContain(SWIFT)
  expect(copied).toContain(en('speeds-figure', '41.7'))
  expect(copied).not.toContain(en('speeds-live-note'))
})

test('136 LT136.10: an answer replaces no element, moves no focus and says nothing', async () => {
  const cell = swappable(busy)
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  const li = row()
  const drawing = svg(tile('generation'))
  const a = li.querySelector('a')!
  a.focus()
  cell.now = () => answer([speeds({ generation: line({ 57: 41.72, 58: 50 }) })])
  await step(5000)
  expect(figure('generation')).toBe(en('speeds-figure', '50.0'))
  expect(row()).toBe(li)
  expect(svg(tile('generation'))).toBe(drawing)
  expect(document.activeElement).toBe(a)
  for (const status of all('[role="status"], [role="alert"]'))
    expect(text(status)).toBe('')
})

test('136 LT136.8: when the row with the focus leaves, the focus goes to the h1', async () => {
  const cell = swappable(() =>
    answer([speeds({ prefill: line({ 0: 100 }), current: [] })]),
  )
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  row().querySelector('a')!.focus()
  cell.now = () => answer([])
  await step(5000)
  expect(rows()).toHaveLength(0)
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

// ── SP138.23, .24: not all counted yet, not recorded ────────────────────

const line138 = (key: string, name: string) =>
  all('p', section()).filter((p) => text(p) === en(key, name))

test('138 SP138.23: after the note, one muted line for each active instance in no current and not in unread, by name', async () => {
  await open({
    list: [
      instance(I1),
      instance(I2, { label: 'Right' }),
      instance('77777777', { label: 'Unread' }),
      instance('88888888', { label: 'Stopped', state: 'inactive' }),
    ],
    gatewaySpeeds: () => answer([speeds()], ['77777777']),
  })
  const found = line138('speeds-not-yet', 'Right')
  expect(found).toHaveLength(1)
  expect(found[0]!.classList.contains('muted')).toBe(true)
  expect(follows(section().querySelector(':scope > p.muted')!, found[0]!)).toBe(
    true,
  )
  for (const other of ['Left', 'Unread', 'Stopped'])
    expect(line138('speeds-not-yet', other), other).toHaveLength(0)
})

test.each<[string, () => Response]>([
  ['unread', () => answer([], null)],
  ['current', () => answer([speeds({ current: undefined })])],
])(
  '138 SP138.23: an older bff’s answer, without %s, says of no instance that it is not counted yet',
  async (_field, gatewaySpeeds) => {
    await open({ gatewaySpeeds })
    expect(text(section())).toContain(en('speeds-title'))
    expect(line138('speeds-not-yet', 'Left')).toHaveLength(0)
  },
)

test('138 SP138.23: only on a good answer', async () => {
  const cell = swappable(() => answer([]))
  await open({ gatewaySpeeds: cell.gatewaySpeeds })
  expect(line138('speeds-not-yet', 'Left')).toHaveLength(1)
  cell.now = refusal(502, 'client-other')
  await step(5000)
  expect(line138('speeds-not-yet', 'Left')).toHaveLength(0)
})

test('138 SP138.24: an unread instance has a p.notice with triangle-alert between the head and the rows, no alert', async () => {
  await open({ gatewaySpeeds: () => answer([speeds()], [I1]) })
  const found = line138('speeds-unread', 'Left')
  expect(found).toHaveLength(1)
  const p = found[0]!
  expect(p.classList.contains('notice')).toBe(true)
  expect(p.querySelector('svg')).not.toBeNull()
  expect(p.getAttribute('role')).toBeNull()
  expect(follows(section().querySelector('h2')!, p)).toBe(true)
  expect(follows(p, section().querySelector('ul')!)).toBe(true)
})

test('138 SP138.24: a row whose every current instance is unread shows no figure; with one that is read it says none', async () => {
  await open({
    list: [instance(I1), instance(I2, { label: 'Right' })],
    gatewaySpeeds: () =>
      answer(
        [
          speeds({ name: 'Alone' }),
          speeds({
            config: C2,
            name: 'Shared',
            instances: [I1, I2],
            current: [I1, I2],
          }),
        ],
        [I1],
      ),
  })
  expect(figure('prefill', row('Alone'))).toBe('')
  expect(figure('generation', row('Alone'))).toBe('')
  expect(figure('prefill', row('Shared'))).toBe(en('speeds-figure-none'))
})

// ── SP138.28: the words ─────────────────────────────────────────────────

test('138 SP138.25, .26, .28: no speeds- text names the gateway but speeds-scope, and speeds-live-unsupported is gone', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(
    Object.keys(file).filter(
      (k) =>
        k.startsWith('speeds-') &&
        k !== 'speeds-scope' &&
        /gateway/i.test(file[k]!),
    ),
  ).toEqual([])
  expect(Object.keys(file)).not.toContain('speeds-live-unsupported')
})

// ── 136 LT136.12: the sheet ─────────────────────────────────────────────

const SHEET = () => readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

test('136 LT136.12: the section is its own query container; 17.5rem beside the charts from 45rem; the charts wrap under 8rem; a tile under 17rem gives the figure a line of its own', async () => {
  await open()
  const rules = rulesOf(SHEET())
  const some = (match: RegExp, prop: string, value: string, inAt = false) =>
    rules.some(
      (r) =>
        r.inAt === inAt &&
        match.test(r.selector) &&
        declOf(r.body, prop) === value,
    )
  // The section the page draws is the container.
  expect(declared(section(), ['container-type'])).toBe('inline-size')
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
  expect(SHEET()).toMatch(
    /@container \(width < 17rem\) \{\s*\.speed-tile[^@]*?flex-basis: 100%/,
  )
})

test('138 design review: a window link does not wrap its icons from its words, the Speed history link and a row’s name alike', async () => {
  await open({ gatewaySpeeds: busy })
  const name = row().querySelector('a')!
  expect(declared(historyLinks()[0]!, ['flex-wrap'])).toBe('nowrap')
  expect(declared(name, ['flex-wrap'])).toBe('nowrap')
  expect(declared(name, ['display'])).not.toBe('inline')
})

test('138 design review: --space-6 above the live row, --space-4 to the Speeds head, --space-2 between the note and a not-yet line', async () => {
  await open({
    list: [instance(I1), instance(I2, { label: 'Right' })],
    gatewaySpeeds: () => answer([speeds()]),
  })
  const top = ['margin-top', 'margin', 'margin-block']
  const live = document.querySelector('main div.usage-updated')!
  expect(declared(live, top)).toBe('var(--space-6)')
  expect(declared(section().querySelector('.speeds-head')!, top)).toBe(
    'var(--space-4)',
  )
  const [notYet] = line138('speeds-not-yet', 'Right')
  expect(declared(notYet!, top)).toBe('var(--space-2)')
})

/** The winning top-level declaration on `el` among `props`, by specificity
 *  then order. */
function declared(el: Element, props: string[]) {
  let best: { rank: number; value: string } | undefined
  for (const r of rulesOf(SHEET())) {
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

test('136 LT136.3, .4: a row is name, instances and two tiles, Prefill first, each line in --fs-sm', async () => {
  await open({ gatewaySpeeds: busy })
  const li = row()
  expect(Array.from(li.children).map((c) => c.className.split(' ')[0])).toEqual(
    ['speed-name', 'muted', 'speed-charts'],
  )
  expect(text(tiles()[0]!)).toContain(en('speeds-prefill'))
  expect(text(tiles()[1]!)).toContain(en('speeds-generation'))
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

test('136 LT136.12: --space-2 between the list and the note', async () => {
  await open()
  const noteEl = section().querySelector(':scope > p.muted')!
  const list = section().querySelector('ul.speed-list')!
  const above = (declared(noteEl, ['margin-top', 'margin']) ?? '0').split(
    /\s+/,
  )[0]
  expect(
    [above, declared(list, ['margin-bottom']) ?? '0'].filter((v) => v !== '0'),
  ).toEqual(['var(--space-2)'])
})

// ── SP138.13: the traffic window ────────────────────────────────────────

test.each<[string, BffOptions]>([
  ['with a tree', {}],
  [
    'with the gateway off',
    {
      gatewayRoutes: refusal(503, 'gateway-unreachable'),
      gatewayEnabled: () =>
        reply(200, { installed: true, enabled: false, state: 'inactive' }),
    },
  ],
])(
  '138 SP138.13: the traffic window %s has no speeds section, no speeds read and no history link',
  async (_name, options) => {
    const page = await openTraffic(options)
    await step(10_000)
    expect(main().querySelector('#gateway-routes')).not.toBeNull()
    expect(main().querySelector('#gateway-speeds')).toBeNull()
    expect(historyLinks()).toHaveLength(0)
    expect(
      page.bff.calls.filter((c) => c.path.startsWith('/api/gateway/speeds')),
    ).toHaveLength(0)
  },
)
