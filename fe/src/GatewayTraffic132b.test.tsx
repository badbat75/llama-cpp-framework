// fe/src/GatewayTraffic132b.test.tsx
// Brief 132 (fe/briefs/132-gateway-live-traffic.md), slice LT4b: the live
// stream, the words and the tokens per second in the tree of the live traffic
// window (brief 134 moved it from Settings > Gateway). "132 LT132.n" is the brief's criterion n; "132 s1" is section 1.
// Nothing of LT4c (the waves). Geometry and colours on screen are the UX
// check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import { fakeStream, HEARTBEAT, trafficEvent } from './test/stream.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

const CHAT = '/v1/chat/completions'
const RESPONSES = '/v1/responses'
const EMBEDDINGS = '/v1/embeddings'
const MODELS = '/v1/models'
const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const EMBED = 'Qwen3-Embedding-0.6B-Q8_0'
const S = '0f902a3d'
const E = '39740683'

type Obj = Record<string, unknown>

const inst = (over: Obj = {}): Obj => ({
  id: S,
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  startable: false,
  switching: null,
  endpoints: [CHAT, RESPONSES],
  service: `strata@${S}`,
  ...over,
})
const embedder = (over: Obj = {}) =>
  inst({
    id: E,
    engine: 'llama.cpp',
    port: 23621,
    endpoints: [EMBEDDINGS],
    service: `llama.cpp@${E}`,
    ...over,
  })
const off = (over: Obj = {}) =>
  inst({
    state: 'inactive',
    health: 'unknown',
    routed: false,
    startable: true,
    ...over,
  })
const model = (name: string, instances: Obj[]) => ({
  name,
  available: true,
  instances,
})
const routes = (...models: ReturnType<typeof model>[]) => ({
  paths: [
    {
      path: '/v1',
      endpoints: [CHAT, RESPONSES, EMBEDDINGS, MODELS],
      answeredByGateway: [MODELS],
      models,
    },
  ],
})
const TWO = routes(model(SWIFT, [inst()]), model(EMBED, [embedder()]))

/** One traffic row; the counts are 0 unless given. */
const row = (over: Obj = {}): Obj => ({
  path: CHAT,
  model: SWIFT,
  engine: 'strata',
  id: S,
  queued: 0,
  receiving: 0,
  held: 0,
  reading: 0,
  working: 0,
  answering: 0,
  sent: 0,
  answered: 0,
  ...over,
})
const speeds = (over: Obj = {}): Obj => ({
  engine: 'strata',
  id: S,
  model: SWIFT,
  readingRate: null,
  answeringRate: null,
  lastReadingRate: null,
  lastAnsweringRate: null,
  ...over,
})
const frame = (traffic: unknown[] = [], engines: unknown = []) => ({
  traffic,
  engines,
})

const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

// ── Helpers ─────────────────────────────────────────────────────────────

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

async function step(ms: number) {
  for (let left = ms; left > 0; left -= 250) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(250, left))
    })
    await settle()
  }
}

type Stream = ReturnType<typeof fakeStream>
type Try = (init?: RequestInit) => Response | Promise<Response>
type Options = BffOptions & {
  body?: unknown
  /** What the n-th try (from 0) answers; default: a new open stream. */
  tries?: (n: number) => Try | null
}

/** The page on a fake clock, with the streams it opened in `streams` and the
 * times of the tries in `at`. */
async function open(options: Options = {}) {
  const { body = TWO, tries, ...rest } = options
  const streams: Stream[] = []
  const at: number[] = []
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, body),
    gatewayTraffic: (init) => {
      const n = at.length
      at.push(Date.now())
      const other = tries?.(n)
      if (other) return other(init) as Response
      const s = fakeStream()
      streams.push(s)
      return s.respond(init)
    },
    ...rest,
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
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
  navigate('#/traffic')
  for (let n = 0; n < 5; n++) await settle()
  const stream = () => {
    expect(streams.length, 'the traffic stream was opened').toBeGreaterThan(0)
    return streams.at(-1)!
  }
  /** Sends one frame on the newest stream. */
  const send = async (f: unknown) => {
    stream().send(trafficEvent(f))
    await settle()
    await step(250)
  }
  return { bff, streams, at, stream, send }
}

const section = () => document.querySelector<HTMLElement>('main')!
const all = (selector: string, el: Element = section()) =>
  Array.from(el.querySelectorAll<HTMLElement>(selector))
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const block = (heading: string) =>
  all('div.gateway-path').find((b) => text(b.querySelector('h2')) === heading)!
const chat = () => block('/chat/completions')
const leafIn = (b: Element, name: string, nth = 0) =>
  all('li.gateway-leaf', b).filter(
    (l) => text(l.querySelector('.gateway-leaf-name')) === name,
  )[nth]!
const swift = () => leafIn(chat(), SWIFT)
const nodeOf = (b: Element) =>
  b.querySelector<HTMLElement>(':scope > .gateway-node')!
const gatewayNode = () => all('.gateway-tree > .gateway-node')[1] as HTMLElement
const serving = (el: Element) =>
  el.querySelector<HTMLElement>('.gateway-serving')
const chips = (el: Element) =>
  all('.gateway-chips > span', el).map((c) => text(c))
const speed = (el: Element) =>
  el.querySelector<HTMLElement>('.gateway-leaf-speed')
const note = () => section().querySelector<HTMLElement>('#gateway-traffic-note')
const reads = (bff: ReturnType<typeof fakeBff>) =>
  bff.calls.filter((c) => c.path === '/api/gateway/traffic').length
/** No number, chip or speed anywhere in the board. */
function expectNoNumbers() {
  expect(all('.gateway-serving')).toEqual([])
  expect(all('.gateway-chips > span')).toEqual([])
  expect(all('.gateway-leaf-speed').map(text).join('')).toBe('')
}
const refusal = (status: number, key: string) => () =>
  reply(status, { key, args: [] })
const n = (key: string, v: number | string) => en(key, String(v))

function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

// ── LT132.12: one reader ────────────────────────────────────────────────

test('132 LT132.12: GET /api/gateway/traffic is read as server-sent events: a heartbeat and other events change nothing, a CRLF event split in two chunks is one frame', async () => {
  const { bff, stream } = await open()
  expect(reads(bff)).toBe(1)
  const wire = trafficEvent(frame([row({ answering: 2 })])).replace(
    /\n/g,
    '\r\n',
  )
  stream().send(HEARTBEAT + 'event: other\ndata: {}\n\n' + wire.slice(0, 20))
  await settle()
  expectNoNumbers()
  stream().send(wire.slice(20))
  await settle()
  await step(250)
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 2))
})

test.each<[string, string]>([
  ['not JSON', 'event: traffic\ndata: {\n\n'],
  ['with no traffic list', trafficEvent({ engines: [] })],
  ['with traffic not a list', trafficEvent({ traffic: 3, engines: [] })],
])(
  '132 LT132.12: a frame %s is ignored: the last one stays',
  async (_, bad) => {
    const { stream, send } = await open()
    await send(frame([row({ reading: 1 })]))
    stream().send(bad)
    await settle()
    await step(250)
    expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  },
)

test.each<[string, unknown]>([
  ['no object', 'row'],
  ['a count as a text', row({ reading: '1', model: EMBED })],
  ['a count below 0', row({ answering: -1 })],
  ['no path', row({ path: undefined })],
])(
  '132 LT132.12: a row that is %s is dropped, the good rows of the frame stay',
  async (_, bad) => {
    const { send } = await open()
    await send(frame([bad, row({ path: RESPONSES, answering: 2 })]))
    expect(text(serving(leafIn(block('/responses'), SWIFT)))).toBe(
      n('gateway-traffic-serving', 2),
    )
    expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 0))
  },
)

test.each<[string, unknown]>([
  ['missing', undefined],
  ['null', null],
])(
  '132 LT132.12: engines %s is "no speed known": the numbers show, every speed is empty',
  async (_, engines) => {
    const { send } = await open()
    await send(frame([row({ answering: 1 })], [speeds({ answeringRate: 9 })]))
    expect(text(speed(swift()))).not.toBe('')
    await send({ traffic: [row({ answering: 1 })], engines })
    expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
    expect(speed(swift())).not.toBeNull()
    expect(text(speed(swift()))).toBe('')
  },
)

test.each<[string, unknown]>([
  ['negative (a counter restarted)', -3],
  ['a text', '41.7'],
  ['not finite (written 1e999)', Symbol('inf')],
])(
  '132 LT132.12, LT132.20: a rate that is %s is null: no figure, never a negative or a 0',
  async (_, rate) => {
    const { stream } = await open()
    let wire = trafficEvent(
      frame(
        [row({ answering: 1 })],
        [speeds({ answeringRate: typeof rate === 'symbol' ? 'INF' : rate })],
      ),
    )
    if (typeof rate === 'symbol') wire = wire.replace('"INF"', '1e999')
    stream().send(wire)
    await settle()
    await step(250)
    expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
    expect(text(speed(swift()))).toBe('')
  },
)

// ── LT132.13: when it is open ───────────────────────────────────────────

test('132 LT132.13: no model in the routes: no stream (with a model, one)', async () => {
  const empty = await open({ body: routes() })
  await step(2000)
  expect(reads(empty.bff)).toBe(0)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  const full = await open()
  expect(reads(full.bff)).toBe(1)
})

test('132 LT132.13 (as 134 LT134.11): a gateway that is off opens no stream', async () => {
  const off = { installed: true, enabled: true, state: 'inactive' }
  const { bff } = await open({
    gatewayRoutes: () => reply(503, { key: 'gateway-unreachable' }),
    gatewayEnabled: () => reply(200, off),
  })
  await step(3000)
  expect(document.body.textContent).toContain(en('gateway-routes-off'))
  expect(reads(bff)).toBe(0)
})

test('132 LT132.13: a first read of the routes that failed opens no stream; the first good one does', async () => {
  let good = false
  const { bff } = await open({
    gatewayRoutes: () =>
      good ? reply(200, TWO) : reply(503, { key: 'gateway-unreachable' }),
  })
  await step(3000)
  expect(reads(bff)).toBe(0)
  good = true
  await step(5000)
  expect(reads(bff)).toBe(1)
})

const liveSwitch = () =>
  section().querySelector<HTMLInputElement>('#gateway-routes-live')!

test('132 LT132.13, LT132.15: Live updates Off aborts the stream and takes every number at once; On opens one new at once', async () => {
  const { bff, stream, send, streams } = await open()
  await send(frame([row({ reading: 1 })], [speeds({ lastAnsweringRate: 44 })]))
  const first = stream()
  fireEvent.click(liveSwitch())
  await settle()
  expect(first.closed, 'aborted').toBe(true)
  expectNoNumbers()
  expect(all('li.gateway-leaf').length).toBeGreaterThan(0)
  expect(
    all('[data-state]', section().querySelector('.gateway-tree')!),
  ).toEqual([])
  await step(10_000)
  expect(reads(bff)).toBe(1)
  expect(text(note())).toBe('')
  fireEvent.click(liveSwitch())
  await settle()
  expect(reads(bff)).toBe(2)
  expect(streams).toHaveLength(2)
})

test('132 LT132.13: a hidden page aborts the stream and tries nothing; visible again opens one new at once', async () => {
  const { bff, stream } = await open()
  const first = stream()
  showTab('hidden')
  await settle()
  expect(first.closed).toBe(true)
  await step(60_000)
  expect(reads(bff)).toBe(1)
  showTab('visible')
  await settle()
  expect(reads(bff)).toBe(2)
})

test('132 LT132.13: a page hidden while waiting to try again drops that timer', async () => {
  const { bff, stream } = await open()
  stream().end()
  await settle()
  showTab('hidden')
  await step(60_000)
  expect(reads(bff)).toBe(1)
})

test('132 LT132.13: leaving the page aborts the stream', async () => {
  const { bff, stream } = await open()
  const first = stream()
  navigate('#/')
  for (let i = 0; i < 4; i++) await settle()
  expect(first.closed).toBe(true)
  await step(60_000)
  expect(reads(bff)).toBe(1)
})

// ── LT132.14: trying again ──────────────────────────────────────────────

/** Seconds between the tries, rounded to the step of the clock. */
const gaps = (at: number[]) =>
  at.slice(1).map((t, i) => Math.round((t - at[i]!) / 1000))

test('132 LT132.14: after a failure: 1 s, doubled up to 30 s', async () => {
  const { at } = await open({
    tries: () => () => Promise.reject(new TypeError('network error')),
  })
  await step(95_000)
  expect(gaps(at).slice(0, 7)).toEqual([1, 2, 4, 8, 16, 30, 30])
})

test('132 LT132.14: a stream that stayed open 30 s starts the waits again at 1 s; one that ended sooner does not', async () => {
  const { at, stream } = await open()
  for (const wait of [1000, 2000, 4000]) {
    stream().end()
    await settle()
    await step(wait)
  }
  expect(gaps(at)).toEqual([1, 2, 4])
  for (let i = 0; i < 4; i++) {
    await step(10_000)
    stream().send(HEARTBEAT)
  }
  stream().end()
  await settle()
  const before = Date.now()
  await step(1000)
  expect(at).toHaveLength(5)
  expect(at[4]! - before).toBeLessThanOrEqual(1000)
})

test.each<[number, string]>([
  [429, 'gateway-traffic-full'],
  [422, 'gateway-traffic-unsupported'],
])(
  '132 LT132.14, LT132.16: after %i %s: every 30 s, the sentence of its key, no number, the still tree stays',
  async (status, key) => {
    const { at } = await open({ tries: () => refusal(status, key) })
    await step(1000)
    expect(text(note())).toBe(en(`api-${key}`))
    expectNoNumbers()
    expect(all('li.gateway-leaf').length).toBeGreaterThan(0)
    await step(90_000)
    expect(gaps(at)).toEqual([30, 30, 30])
    expect(text(note())).toBe(en(`api-${key}`))
  },
)

test('132 LT132.14 (as 134 LT134.15): 401 on the stream with a tree: the session is over, the tree stays, no further try', async () => {
  const { bff } = await open({ tries: () => refusal(401, 'session-required') })
  await step(1000)
  expect(text(note())).toBe(en('gateway-traffic-session-ended'))
  expect(all('li.gateway-leaf').length).toBeGreaterThan(0)
  await step(60_000)
  expect(reads(bff)).toBe(1)
})

test('132 LT132.14 (as 134 LT134.16): 403 on the stream ends on the sign-in page, no further try', async () => {
  const { bff } = await open({
    tries: () => refusal(403, 'session-not-administrator'),
  })
  await step(1000)
  expect(document.body.textContent).toContain(en('session-revoked'))
  expect(all('li.gateway-leaf')).toEqual([])
  await step(60_000)
  expect(reads(bff)).toBe(1)
})

test('132 LT132.14: 422 gateway-not-installed on the stream shows not installed (134 LT134.13), no further try', async () => {
  const { bff } = await open({
    tries: () => refusal(422, 'gateway-not-installed'),
  })
  await step(1000)
  expect(document.body.textContent).toContain(
    en('gateway-traffic-not-installed'),
  )
  await step(60_000)
  expect(reads(bff)).toBe(1)
})

// ── LT132.15: what a lost stream leaves ─────────────────────────────────

test('132 LT132.15, LT132.16: after the end the last frame stays 3 s; with no new one, numbers, chips, speeds and line states go and it says so', async () => {
  const { stream, send } = await open({
    tries: (i) =>
      i === 0 ? null : () => Promise.reject(new TypeError('network error')),
  })
  await send(
    frame([row({ working: 1, held: 1 })], [speeds({ lastAnsweringRate: 44 })]),
  )
  stream().end()
  await settle()
  await step(2500)
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  expect(text(note())).toBe('')
  await step(750)
  expectNoNumbers()
  expect(
    all('[data-state]', section().querySelector('.gateway-tree')!),
  ).toEqual([])
  expect(text(note())).toBe(en('gateway-traffic-lost'))
})

test('132 LT132.15: one quick reconnection does not blink', async () => {
  const { stream, send, streams } = await open()
  await send(frame([row({ answering: 1 })]))
  stream().end()
  await settle()
  await step(1000)
  expect(streams).toHaveLength(2)
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  await send(frame([row({ answering: 1 })]))
  await step(5000)
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  expect(text(note())).toBe('')
})

test('132 LT132.15, LT132.19: the first frame of each stream is the zero of the comparisons', async () => {
  const { stream, send } = await open()
  await send(frame([row({ answered: 10 })]))
  expect(chips(swift())).toEqual([])
  stream().end()
  await settle()
  await step(1000)
  await send(frame([row({ answered: 40 })]))
  expect(chips(swift())).toEqual([])
  await send(frame([row({ answered: 41 })]))
  expect(chips(swift())).toEqual([n('gateway-traffic-answered', 1)])
})

test('132 LT132.15, LT132.16: a 429 while a frame is still held: the frame stays its 3 s with the note empty, then the numbers go and the note says the limit, not lost; next try 30 s later', async () => {
  const { at, stream, send } = await open({
    tries: (i) => (i === 0 ? null : refusal(429, 'gateway-traffic-full')),
  })
  await send(frame([row({ answering: 1 })]))
  stream().end()
  await settle()
  await step(1500)
  expect(at, 'the 429 has arrived').toHaveLength(2)
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  expect(text(note())).toBe('')
  await step(1750)
  expectNoNumbers()
  expect(text(note())).toBe(en('api-gateway-traffic-full'))
  await step(30_000)
  expect(gaps(at)).toEqual([1, 30])
})

// ── LT132.16: saying it ─────────────────────────────────────────────────

test('132 LT132.16: (as 134 LT134.8) span#gateway-traffic-note, role status, alone in the strip and empty while a frame is held', async () => {
  const { send } = await open()
  await send(frame())
  const el = note()!
  expect(el, '#gateway-traffic-note').not.toBeNull()
  expect(el.tagName).toBe('SPAN')
  expect(el.getAttribute('role')).toBe('status')
  expect(el.parentElement!.matches('div.logs-strip')).toBe(true)
  expect(el.textContent).toBe('')
})

test('132 LT132.16: a first try that brings no frame says the numbers are not arriving after 3 s, not before', async () => {
  await open()
  await step(2500)
  expect(note()).not.toBeNull()
  expect(text(note())).toBe('')
  await step(750)
  expect(text(note())).toBe(en('gateway-traffic-lost'))
})

test('132 LT132.16: the sentence is set once per kind, not again at each try; a frame empties it', async () => {
  let works = false
  const { streams, send } = await open({
    tries: () =>
      works ? null : () => Promise.reject(new TypeError('network error')),
  })
  await step(3500)
  expect(text(note())).toBe(en('gateway-traffic-lost'))
  let changes = 0
  const watch = new MutationObserver((r) => (changes += r.length))
  watch.observe(note()!, {
    subtree: true,
    childList: true,
    characterData: true,
  })
  await step(30_000)
  expect(changes).toBe(0)
  watch.disconnect()
  works = true
  await step(31_000)
  expect(streams.length).toBeGreaterThan(0)
  await send(frame())
  expect(text(note())).toBe('')
})

test('132 LT132.16: (as 134 LT134.8) with the poll stale the one sentence is the stale one, not the stream’s', async () => {
  let ok = true
  await open({
    gatewayRoutes: () =>
      ok ? reply(200, TWO) : reply(503, { key: 'gateway-unreachable' }),
    tries: () => () => Promise.reject(new TypeError('network error')),
  })
  ok = false
  await step(20_000)
  expect(text(note())).toContain(
    en('stale-state', '\u0000').split('\u0000')[0]!.trim(),
  )
  expect(text(note())).not.toContain(en('gateway-traffic-lost'))
})

// ── LT132.17: numbers ───────────────────────────────────────────────────

test('132 LT132.17: before any frame there is no number at all', async () => {
  await open()
  await settle()
  expectNoNumbers()
})

test('132 LT132.17: serving is reading, working and answering, in a strong: per row, summed per path node; a row the frame does not hold is a true 0, muted', async () => {
  const { send } = await open({
    body: routes(
      model(SWIFT, [inst()]),
      model('other', [inst({ id: 'bb' })]),
      model(EMBED, [embedder()]),
    ),
  })
  await send(
    frame([
      row({ reading: 1, working: 2, answering: 4, held: 8, receiving: 16 }),
      row({ model: 'other', id: 'bb', answering: 1 }),
      row({ path: MODELS, model: null, engine: null, id: null, answered: 1 }),
    ]),
  )
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 7))
  expect(serving(swift())!.querySelector('strong')?.textContent).toBe('7')
  expect(text(serving(nodeOf(chat())))).toBe(n('gateway-traffic-serving', 8))
  expect(text(serving(nodeOf(block('/embeddings'))))).toBe(
    n('gateway-traffic-serving', 0),
  )
  const idle = serving(leafIn(block('/responses'), SWIFT))!
  expect(text(idle)).toBe(n('gateway-traffic-serving', 0))
  expect(
    idle.matches('.muted') ||
      rulesOf(CSS()).some(
        (r) =>
          declOf(r.body, 'color') === 'var(--muted)' &&
          r.selector.includes('gateway-serving') &&
          idle.matches(r.selector),
      ),
    'a 0 is muted',
  ).toBe(true)
  expect(serving(nodeOf(block('/models')))).toBeNull()
  expect(serving(gatewayNode())).toBeNull()
})

test('132 LT132.17: the node of Paths not known carries no number; its row does', async () => {
  const { send } = await open({
    body: routes(model(SWIFT, [inst({ endpoints: null })])),
  })
  await send(frame([row({ answering: 1 })]))
  const last = block(en('gateway-traffic-unknown-paths'))
  expect(serving(nodeOf(last))).toBeNull()
  expect(serving(leafIn(last, SWIFT))).not.toBeNull()
})

test('132 LT132.17: a Paths not known instance with traffic on two paths has one row that says their sum once; each path node counts its own', async () => {
  const { send } = await open({
    body: routes(model(SWIFT, [inst({ endpoints: null })])),
  })
  await send(
    frame([row({ answering: 1 }), row({ path: RESPONSES, reading: 2 })]),
  )
  expect(all('li.gateway-leaf')).toHaveLength(1)
  const leaf = leafIn(block(en('gateway-traffic-unknown-paths')), SWIFT)
  expect(text(serving(leaf))).toBe(n('gateway-traffic-serving', 3))
  expect(chips(leaf)).toEqual([
    n('gateway-traffic-in', 2),
    n('gateway-traffic-out', 1),
  ])
  expect(text(serving(nodeOf(chat())))).toBe(n('gateway-traffic-serving', 1))
  expect(text(serving(nodeOf(block('/responses'))))).toBe(
    n('gateway-traffic-serving', 2),
  )
  expect(chips(nodeOf(chat()))).toEqual([])
  expect(chips(nodeOf(block('/responses')))).toEqual([])
})

// ── LT132.18: chips ─────────────────────────────────────────────────────

const FOUR = [
  n('gateway-traffic-in', 3),
  n('gateway-traffic-working', 3),
  n('gateway-traffic-out', 4),
]

test('132 LT132.18: chips in the order in, working, out, waiting, each an aria-hidden icon and its words; only the counts above 0', async () => {
  const { send } = await open()
  await send(
    frame([
      row({
        receiving: 1,
        reading: 2,
        working: 3,
        answering: 4,
        held: 2,
      }),
    ]),
  )
  expect(chips(swift())).toEqual([...FOUR, n('gateway-traffic-waiting', 2)])
  for (const chip of all('.gateway-chips > span', swift()))
    expect(chip.querySelector('[aria-hidden="true"]')).not.toBeNull()
  await send(frame([row({ working: 1 })]))
  expect(chips(swift())).toEqual([n('gateway-traffic-working', 1)])
  await send(frame([row()]))
  expect(chips(swift())).toEqual([])
})

test('132 LT132.18: the Gateway node holds the sums of the whole frame, queued among the waiting', async () => {
  const { send } = await open()
  await send(
    frame([
      row({ receiving: 1, reading: 1, answering: 1, held: 1, queued: 2 }),
      row({ path: RESPONSES, working: 1 }),
      row({
        path: EMBEDDINGS,
        model: null,
        engine: null,
        id: null,
        queued: 1,
        receiving: 1,
      }),
    ]),
  )
  expect(chips(gatewayNode())).toEqual([
    n('gateway-traffic-in', 3),
    n('gateway-traffic-working', 1),
    n('gateway-traffic-out', 1),
    n('gateway-traffic-waiting', 4),
  ])
})

test('132 LT132.18, 132 s1: a path node holds only what no row carries: queued, receiving, a request whose instance is not known', async () => {
  const { send } = await open()
  await send(
    frame([
      row({ reading: 1, answering: 1, queued: 2 }),
      row({ model: null, engine: null, id: null, receiving: 1 }),
      row({ id: 'nobody', answering: 1 }),
    ]),
  )
  expect(chips(nodeOf(chat()))).toEqual([
    n('gateway-traffic-in', 1),
    n('gateway-traffic-out', 1),
    n('gateway-traffic-waiting', 2),
  ])
  expect(chips(swift())).toEqual([
    n('gateway-traffic-in', 1),
    n('gateway-traffic-out', 1),
  ])
})

const HELD = (over: Obj = {}) =>
  row({ engine: null, id: null, held: 1, ...over })
const WAITING = [n('gateway-traffic-waiting', 1)]

test('132 s1: a held request goes to the row when the model has one row under the path', async () => {
  const { send } = await open()
  await send(frame([HELD()]))
  expect(chips(swift())).toEqual(WAITING)
  expect(chips(nodeOf(chat()))).toEqual([])
})

test.each<[string, Obj]>([
  [
    'a switch’s target',
    {
      startable: true,
      switching: { phase: 'starting', target: 'bb', stopping: [] },
    },
  ],
  ['activating', { state: 'activating' }],
])(
  '132 s1: of several rows the held request goes to the only one that is %s',
  async (_, over) => {
    const { send } = await open({
      body: routes(model(SWIFT, [off(), off({ id: 'bb', ...over })])),
    })
    await send(frame([HELD()]))
    expect(chips(leafIn(chat(), SWIFT, 1))).toEqual(WAITING)
    expect(chips(leafIn(chat(), SWIFT, 0))).toEqual([])
    expect(chips(nodeOf(chat()))).toEqual([])
  },
)

test('132 s1: with several stopped instances the held request is on the path node', async () => {
  const { send } = await open({
    body: routes(model(SWIFT, [off(), off({ id: 'bb' })])),
  })
  await send(frame([HELD()]))
  expect(chips(nodeOf(chat()))).toEqual(WAITING)
  for (const leaf of all('li.gateway-leaf', chat()))
    expect(chips(leaf)).toEqual([])
})

test('132 s1: traffic on a path the model is not listed under adds the row at the end of that path, and it stays', async () => {
  const { send } = await open({
    body: routes(
      model(SWIFT, [inst({ endpoints: [CHAT] })]),
      model(EMBED, [embedder()]),
    ),
  })
  await send(frame([row({ path: EMBEDDINGS, answering: 1 })]))
  const names = () =>
    all('li.gateway-leaf', block('/embeddings')).map((l) =>
      text(l.querySelector('.gateway-leaf-name')),
    )
  expect(names()).toEqual([EMBED, SWIFT])
  await send(frame([]))
  await step(10_000)
  expect(names()).toEqual([EMBED, SWIFT])
})

// ── LT132.19: short answers ─────────────────────────────────────────────

test('132 LT132.19: answered 10, 14, 15 a second apart: "4 answered", "5 answered", gone 3 s after the last growth; muted and last of the chips', async () => {
  const { send } = await open()
  await send(frame([row({ answered: 10 })]))
  await step(750)
  await send(frame([row({ answered: 14, working: 1 })]))
  expect(chips(swift())).toEqual([
    n('gateway-traffic-working', 1),
    n('gateway-traffic-answered', 4),
  ])
  await step(750)
  await send(frame([row({ answered: 15 })]))
  expect(chips(swift())).toEqual([n('gateway-traffic-answered', 5)])
  const chip = all('.gateway-chips > span', swift())[0]!
  expect(
    chip.matches('.muted') ||
      rulesOf(CSS()).some(
        (r) =>
          declOf(r.body, 'color') === 'var(--muted)' &&
          chip.matches(r.selector),
      ),
    'muted',
  ).toBe(true)
  await step(2500)
  expect(chips(swift())).toHaveLength(1)
  await step(1000)
  expect(chips(swift())).toEqual([])
})

test('132 LT132.19: not said while the row is answering', async () => {
  const { send } = await open()
  await send(frame([row({ answered: 1 })]))
  await send(frame([row({ answered: 3, answering: 1 })]))
  expect(chips(swift())).toEqual([n('gateway-traffic-out', 1)])
})

test('132 LT132.19: a total that goes down is a new zero, never a negative count', async () => {
  const { send } = await open()
  await send(frame([row({ answered: 50 })]))
  await send(frame([row({ answered: 2 })]))
  expect(serving(swift())).not.toBeNull()
  expect(chips(swift())).toEqual([])
  await send(frame([row({ answered: 3 })]))
  expect(chips(swift())).toEqual([n('gateway-traffic-answered', 1)])
})

test('132 LT132.19: the /models row says its own', async () => {
  const { send } = await open()
  const total = (answered: number) =>
    frame([
      row({ path: MODELS, model: null, engine: null, id: null, answered }),
    ])
  await send(total(1))
  await send(total(3))
  expect(chips(block('/models').querySelector('li')!)).toEqual([
    n('gateway-traffic-answered', 2),
  ])
})

// ── LT132.20: tokens per second ─────────────────────────────────────────

test('132 LT132.20: every row of a model has its speed span, empty without a figure', async () => {
  const { send } = await open()
  await send(frame([row({ answering: 1 })]))
  const leaves = all('li.gateway-leaf')
  expect(leaves.length).toBeGreaterThan(2)
  for (const leaf of leaves) {
    expect(speed(leaf)?.tagName).toBe('SPAN')
    expect(text(speed(leaf))).toBe('')
  }
})

const reading = (v: string) => en('gateway-traffic-speed-reading', v)
const answering = (v: string) => en('gateway-traffic-speed-answering', v)

test.each<[string, Obj, Obj, string[]]>([
  [
    'reading, with a reading rate',
    { reading: 1 },
    { readingRate: 1240.4, lastReadingRate: 5 },
    [reading('1,240')],
  ],
  [
    'working, with a reading rate',
    { working: 1 },
    { readingRate: 41.72 },
    [reading('41.7')],
  ],
  [
    'answering, with a rate of 0',
    { answering: 1 },
    { answeringRate: 0 },
    [answering('0.0')],
  ],
  [
    'working, with both rates',
    { working: 1 },
    { readingRate: 100.4, answeringRate: 99.94 },
    [reading('100'), answering('99.9')],
  ],
  [
    'answering only, with a reading rate (another request’s)',
    { answering: 1 },
    { readingRate: 7, lastAnsweringRate: 44 },
    [],
  ],
])('132 LT132.20: %s', async (_, counts, rates, want) => {
  const { send } = await open()
  await send(frame([row(counts)], [speeds(rates)]))
  const got = speed(swift())!
  if (want.length === 0) {
    // Neither rate applies to what the row does: the last answer's.
    expect(text(got)).toBe(en('gateway-traffic-speed-last-answered', '44.0'))
    return
  }
  for (const w of want) expect(text(got)).toContain(w)
  expect(all('strong', got).map(text)).toHaveLength(want.length)
})

test.each<[string, Obj, string]>([
  [
    'both',
    { lastReadingRate: 812.4, lastAnsweringRate: 44 },
    en('gateway-traffic-speed-last', '812', '44.0'),
  ],
  [
    'the reading one only',
    { lastReadingRate: 812.4 },
    en('gateway-traffic-speed-last-read', '812'),
  ],
  [
    'the answering one only',
    { lastAnsweringRate: 44 },
    en('gateway-traffic-speed-last-answered', '44.0'),
  ],
])(
  '132 LT132.20: nothing served, the last answer’s speed (%s), labelled and muted',
  async (_, rates, want) => {
    const { send } = await open()
    await send(frame([], [speeds(rates)]))
    const got = speed(swift())!
    expect(text(got)).toBe(want)
    expect(
      got.matches('.muted') ||
        got.querySelector('.muted') !== null ||
        rulesOf(CSS()).some(
          (r) =>
            declOf(r.body, 'color') === 'var(--muted)' &&
            got.matches(r.selector),
        ),
      'muted',
    ).toBe(true)
  },
)

test('132 LT132.20: a request with no live figure yet shows the last answer’s', async () => {
  const { send } = await open()
  await send(frame([row({ reading: 1 })], [speeds({ lastAnsweringRate: 44 })]))
  expect(text(speed(swift()))).toBe(
    en('gateway-traffic-speed-last-answered', '44.0'),
  )
})

test('132 LT132.20: the figure belongs to the (engine, id, model): the same under each path, no other row’s', async () => {
  const { send } = await open({
    body: routes(model(SWIFT, [inst()]), model('other', [inst()])),
  })
  await send(
    frame(
      [],
      [
        speeds({ lastAnsweringRate: 44 }),
        speeds({ engine: 'llama.cpp', lastAnsweringRate: 1 }),
        speeds({ id: 'bb', model: 'other', lastAnsweringRate: 2 }),
      ],
    ),
  )
  const want = en('gateway-traffic-speed-last-answered', '44.0')
  expect(text(speed(swift()))).toBe(want)
  expect(text(speed(leafIn(block('/responses'), SWIFT)))).toBe(want)
  expect(text(speed(leafIn(chat(), 'other')))).toBe('')
  expect(serving(gatewayNode())).toBeNull()
  expect(text(gatewayNode())).not.toContain('tokens/s')
})

// ── LT132.21: still lines ───────────────────────────────────────────────

/** jsdom draws no boxes: a path node and a row are given theirs, so that a
 * line is known by where it ends. */
function boxes() {
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      let b = { x: 0, y: 0, width: 0, height: 0 }
      if (this.matches('li.gateway-leaf'))
        b = { x: 128, y: 260, width: 600, height: 64 }
      else if (this.closest('.gateway-path') && this.matches('.gateway-node'))
        b = { x: 76, y: 200, width: 160, height: 40 }
      return {
        ...b,
        top: b.y,
        left: b.x,
        right: b.x + b.width,
        bottom: b.y + b.height,
        toJSON: () => b,
      } as DOMRect
    },
  )
}
const ONE = {
  paths: [
    {
      path: '/v1',
      endpoints: [CHAT],
      answeredByGateway: [],
      models: [model(SWIFT, [inst()])],
    },
  ],
}
const lineAt = (x: number) =>
  all('path.gateway-line').find((p) =>
    new RegExp(`L${x} \\d+$`).test(p.getAttribute('d') ?? ''),
  )!
const nodeLineEl = () => lineAt(76)
const rowLineEl = () => lineAt(128)
const stateAttr = (el: Element) => el.getAttribute('data-state')

test.each<[string, Obj, string | null]>([
  ['working', { working: 1 }, 'working'],
  ['waiting', { held: 1 }, 'waiting'],
  ['waiting and working', { held: 1, working: 1 }, 'waiting'],
  ['reading and answering', { reading: 1, answering: 1 }, null],
])(
  '132 LT132.21: a row %s: data-state on the row and its base line',
  async (_, counts, want) => {
    boxes()
    const { send } = await open({ body: ONE })
    await send(frame([row(counts)]))
    expect(stateAttr(swift())).toBe(want)
    expect(stateAttr(rowLineEl())).toBe(want)
  },
)

test('132 LT132.21: the path node’s line shows its own waiting; the Gateway node shows that anything waits', async () => {
  boxes()
  const { send } = await open({ body: ONE })
  await send(frame([row({ queued: 1 })]))
  expect(stateAttr(nodeLineEl())).toBe('waiting')
  expect(stateAttr(swift())).toBeNull()
  expect(stateAttr(gatewayNode())).toBe('waiting')
  await send(frame([row()]))
  expect(stateAttr(nodeLineEl())).toBeNull()
  expect(stateAttr(gatewayNode())).toBeNull()
})

function CSS() {
  return readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
}
/** The selector list's members: a comma inside parentheses, as in
 * `:not(a, b)`, separates nothing. */
function topParts(selector: string): string[] {
  const out = ['']
  let depth = 0
  for (const c of selector) {
    if (c === '(') depth++
    else if (c === ')') depth--
    if (c === ',' && depth === 0) out.push('')
    else out[out.length - 1] += c
  }
  return out.map((p) => p.trim())
}
/** The declarations of the top-level rules that reach `el`. */
function declared(el: Element) {
  return rulesOf(CSS())
    .filter(
      (r) =>
        !r.inAt &&
        topParts(r.selector).some((p) => !p.includes('::') && el.matches(p)),
    )
    .map((r) => r.body)
    .join(';')
}

test('132 LT132.21: the sheet: a waiting line, row and Gateway node are dashed in --warning; a working row has the accent border on --accent-soft and its line is 4 px', async () => {
  boxes()
  const { send } = await open({ body: ONE })
  await send(frame([row({ held: 1 })]))
  for (const el of [swift(), gatewayNode()])
    expect(declared(el)).toContain('dashed')
  expect(declared(swift())).toContain('var(--warning)')
  expect(declared(rowLineEl())).toContain('stroke-dasharray')
  expect(declared(rowLineEl())).toContain('var(--warning)')
  await send(frame([row({ working: 1 })]))
  expect(declared(swift())).toContain('var(--accent)')
  expect(declared(swift())).toContain('var(--accent-soft)')
  expect(declared(rowLineEl())).toMatch(/stroke-width:\s*4px/)
})

// ── LT132.22: the legend ────────────────────────────────────────────────

test('132 LT132.22: after the note, the list of the four icons and words, the board and the speed note, there before any frame', async () => {
  await open()
  const legend = section().querySelector('ul.gateway-legend')!
  expect(legend, 'ul.gateway-legend').not.toBeNull()
  expect(legend.getAttribute('role')).toBe('list')
  expect(all('li', legend).map(text)).toEqual([
    en('gateway-traffic-legend-in'),
    en('gateway-traffic-legend-out'),
    en('gateway-traffic-legend-working'),
    en('gateway-traffic-legend-waiting'),
  ])
  for (const li of all('li', legend))
    expect(li.querySelector('[aria-hidden="true"]')).not.toBeNull()
  const board = legend.nextElementSibling!
  expect(board.matches('div.gateway-board')).toBe(true)
  const p = board.nextElementSibling!
  expect(p.matches('p.muted')).toBe(true)
  expect(text(p)).toBe(en('gateway-traffic-note-speed'))
  expect(
    note()!.compareDocumentPosition(legend) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('132 LT132.22: no board, no legend', async () => {
  await open({ body: routes() })
  expect(section().querySelector('.gateway-legend')).toBeNull()
})

// ── LT132.23: what is not said ──────────────────────────────────────────

test('132 LT132.23: the board is no live region; a frame replaces no element and moves no focus; an equal frame changes nothing', async () => {
  const { send } = await open()
  const f = frame(
    [row({ answering: 1, answered: 1 })],
    [speeds({ answeringRate: 41.7 })],
  )
  await send(f)
  const board = section().querySelector('.gateway-board')!
  expect(text(serving(swift()))).toBe(n('gateway-traffic-serving', 1))
  expect(
    board.querySelectorAll('[role="status"], [role="alert"], [aria-live]'),
  ).toHaveLength(0)
  expect(board.closest('[aria-live]')).toBeNull()
  const leaf = swift()
  const link = leaf.querySelector('a')!
  act(() => link.focus())
  let changes = 0
  // The lines' layer is left out: a lit line's wave moves of itself (LT4c).
  const watch = new MutationObserver(
    (r) =>
      (changes += r.filter(
        (m) => !(m.target as Element).closest?.('svg.gateway-lines'),
      ).length),
  )
  watch.observe(board, {
    subtree: true,
    childList: true,
    characterData: true,
    attributes: true,
  })
  await send(structuredClone(f))
  await step(250)
  expect(changes, 'an equal frame').toBe(0)
  await send(
    frame([row({ answering: 2, answered: 1 })], [speeds({ answeringRate: 9 })]),
  )
  expect(swift()).toBe(leaf)
  expect(document.activeElement).toBe(link)
  watch.disconnect()
})

// ── The design review ───────────────────────────────────────────────────

test('132 LT132.22 (design review A2): against an older gateway, with no endpoints and no live numbers, there is no legend and no speed note', async () => {
  await open({
    body: routes(model(SWIFT, [inst({ endpoints: null })])),
    tries: () => refusal(422, 'gateway-traffic-unsupported'),
  })
  await step(1000)
  expect(text(note())).toBe(en('api-gateway-traffic-unsupported'))
  expect(all('li.gateway-leaf')).toHaveLength(1)
  expect(section().querySelector('.gateway-legend')).toBeNull()
  expect(section().textContent).not.toContain(en('gateway-traffic-note-speed'))
})
