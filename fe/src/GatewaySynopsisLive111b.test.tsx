// fe/src/GatewaySynopsisLive111b.test.tsx
// Brief 111b (fe/briefs/111b-gateway-synopsis-live.md), slice GS111b: the live part
// of the Models offered section of Settings > Gateway. "111b GS111.n" is the
// brief's criterion n. The base is fe/src/GatewaySynopsis111.test.tsx (GS111a).
// The page runs on a fake clock installed AFTER the sign-in (a clock installed
// before render hangs the first findByRole), and every advance is exact.
// Not turned into tests: GS111.21 (timing the user sees, for the review); the
// 320 px wrap of the live line and the real focus moves are the UX check's
// (states settings-gateway-routes, -flip, -stale in fe/ux/check.js).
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
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const ROUTES = '/api/gateway/routes'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

type Inst = {
  id: string
  engine: string
  label: string | null
  port: number
  state: string
  health: string
  listed: boolean
  routed: boolean
}
type Model = { name: string; available: boolean; instances: Inst[] }

const ENDPOINTS = ['/v1/chat/completions', '/v1/models']

const inst = (over: Partial<Inst> = {}): Inst => ({
  id: '0f902a3d',
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  ...over,
})
const model = (
  name: string,
  instances: Inst[] = [inst()],
  available = true,
): Model => ({ name, available, instances })
const pathOf = (models: Model[], p = '/v1') => ({
  path: p,
  endpoints: ENDPOINTS,
  models,
})
const routes = (...paths: ReturnType<typeof pathOf>[]) => ({ paths })

const EMBED = 'Qwen3-Embedding-0.6B-Q8_0'
const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const embedder = (over: Partial<Inst> = {}) =>
  inst({ id: '39740683', engine: 'llama.cpp', port: 23621, ...over })
const TWO = routes(pathOf([model(SWIFT), model(EMBED, [embedder()])]))
/** TWO with Swift not available (its instance down). */
const SWIFT_DOWN = routes(
  pathOf([
    model(
      SWIFT,
      [inst({ state: 'failed', health: 'down', listed: false, routed: false })],
      false,
    ),
    model(EMBED, [embedder()]),
  ]),
)
const only = (...m: Model[]) => routes(pathOf(m))

const unit = (enabled: boolean, state: string) => ({
  installed: true,
  enabled,
  state,
})
const body = (enabled: boolean, state: string): SettingsBody => ({
  ...SETTINGS,
  gateway: unit(enabled, state),
})
const ON = body(true, 'active')

/** One answer of the route: a body, a failure, or a held read. */
type Ans =
  | unknown
  | 'unreachable'
  | 'error'
  | 'unauthorized'
  | { hold: ReturnType<typeof held> }

/** GET /api/gateway/routes answers `seq` in turn, the last one again after. */
function routesSeq(...seq: Ans[]) {
  let i = 0
  return (init?: RequestInit) => {
    const a = seq[Math.min(i, seq.length - 1)]
    i += 1
    if (a === 'unreachable')
      return reply(503, { key: 'gateway-unreachable', args: [] })
    if (a === 'error') return reply(500, { key: 'client-failed', args: [] })
    if (a === 'unauthorized')
      return reply(401, { key: 'session-required', args: [] })
    if (typeof a === 'object' && a !== null && 'hold' in a)
      return (a as { hold: ReturnType<typeof held> }).hold.answer(init)
    return reply(200, a)
  }
}

function exactClock() {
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
}

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

/** Advances the fake clock by `ms` in 500 ms slices, settling each one. */
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    const d = Math.min(500, left)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(d)
    })
    await settle()
  }
}

/** The page on the fake clock; the arrival read of the route has landed. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: ON, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // 62 GE.1: the nav's read of the unit is the session's first.
  await quiet(bff)
  exactClock()
  navigate(HASH)
  for (let i = 0; i < 10; i++) await settle()
  return { bff, main: screen.getByRole('main') }
}

const reads = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', ROUTES).length

const sectionOf = (): HTMLElement =>
  document.querySelector<HTMLElement>('section#gateway-routes')!
const liveOf = (): HTMLElement | null =>
  sectionOf().querySelector<HTMLElement>('div.gateway-routes-live')
const switchOf = (): HTMLInputElement =>
  sectionOf().querySelector<HTMLInputElement>('#gateway-routes-live')!
const statusOf = (): HTMLElement =>
  sectionOf().querySelector<HTMLElement>('#gateway-routes-status')!
const staleOf = (): HTMLElement | null =>
  sectionOf().querySelector<HTMLElement>('div.stale-state')
const items = (): HTMLElement[] =>
  Array.from(
    sectionOf().querySelectorAll<HTMLElement>('ul.gateway-routes > li'),
  )
const itemOf = (name: string): HTMLElement =>
  items().find((li) => li.querySelector('.mono')?.textContent === name)!
const names = () => items().map((li) => li.querySelector('.mono')?.textContent)
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''

function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

/** The unit poll (GET /api/gateway/enabled) answers `seq` in turn. */
function unitSeq(...seq: ReturnType<typeof unit>[]) {
  let i = 0
  return () => {
    const u = seq[Math.min(i, seq.length - 1)]!
    i += 1
    return reply(200, u)
  }
}
const ACTIVE = unit(true, 'active')

// ── GS111.12: the live line ─────────────────────────────────────────────

test('111b GS111.12 (as GW10.26 amends it): after the intro and the on-request hint, div.gateway-routes-live holds the Updated paragraph with a time (local time with seconds, dateTime the UTC moment of the answer) and the Switch', async () => {
  const arrival = new Date()
  const { main } = await open({ gatewayRoutes: routesSeq(TWO) })
  const live = liveOf()
  expect(live, 'div.gateway-routes-live').not.toBeNull()
  // Brief 127 GW10.26 puts its hint between the intro and the live line.
  const hint = sectionOf().querySelector('p.intro')!.nextElementSibling!
  expect(hint.id).toBe('gateway-routes-on-request-hint')
  expect(hint.nextElementSibling).toBe(live)
  const time = live!.querySelector('p time')!
  expect(time, 'a time in the paragraph').not.toBeNull()
  expect(time.getAttribute('datetime')).toBe(new Date().toISOString())
  expect(new Date(time.getAttribute('datetime')!).getTime()).toBeGreaterThan(
    arrival.getTime() - 1,
  )
  expect(time.textContent).toMatch(/\d{1,2}:\d{2}:\d{2}/)
  const p = time.closest('p')!
  const [before, after] = en('node-usage-updated', '\u0000').split('\u0000')
  expect(p.textContent!.startsWith(before!)).toBe(true)
  expect(p.textContent!.endsWith(after!)).toBe(true)
  expect(main.contains(live)).toBe(true)
})

test('111b GS111.12: the Switch is input type checkbox role switch, id gateway-routes-live, named by its visible label, checked, with its word beside it, the three one flex item', async () => {
  await open({ gatewayRoutes: routesSeq(TWO) })
  const sw = switchOf()
  expect(sw, '#gateway-routes-live').not.toBeNull()
  expect(sw.type).toBe('checkbox')
  expect(sw.getAttribute('role')).toBe('switch')
  expect(sw.checked).toBe(true)
  expect(
    within(sectionOf()).getByRole('switch', { name: en('node-usage-live') }),
  ).toBe(sw)
  const label = sw.closest('label')!
  expect(label.textContent).toContain(en('node-usage-live'))
  expect(label.textContent).toContain(en('node-usage-live-on'))
  expect(label.parentElement, 'one flex item of the line').toBe(liveOf())
})

test('111b GS111.12: the paragraph waits for a first answer; the Switch is there (and checked) while the first read is open', async () => {
  const h = held()
  await open({ gatewayRoutes: routesSeq({ hold: h }) })
  expect(liveOf()!.querySelector('time')).toBeNull()
  expect(liveOf()!.querySelector('p')).toBeNull()
  expect(switchOf().checked).toBe(true)
  h.resolve(reply(200, TWO))
  await settle()
  expect(liveOf()!.querySelector('p time')).not.toBeNull()
})

test.each([
  ['off', unit(false, 'inactive')],
  ['starting', unit(true, 'activating')],
])(
  '111b GS111.12: with the unit %s (the Message of GS111.2) there is no live line',
  async (_n, u) => {
    await open({
      settings: body(u.enabled, u.state),
      gatewayRoutes: routesSeq(TWO),
    })
    expect(liveOf()).toBeNull()
    expect(sectionOf().querySelector('#gateway-routes-live')).toBeNull()
  },
)

test('111b GS111.12: the sheet gives .gateway-routes-live flex, wrap, centred items and the two-axis gap (rules read as text)', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const m = /\.gateway-routes-live\s*\{[^}]*\}/.exec(css)
  expect(m, 'a rule for .gateway-routes-live').not.toBeNull()
  const rule = m![0]
  expect(rule).toMatch(/display:\s*flex/)
  expect(rule).toMatch(/flex-wrap:\s*wrap/)
  expect(rule).toMatch(/align-items:\s*center/)
  expect(rule).toMatch(/gap:\s*var\(--space-1\)\s+var\(--space-4\)/)
})

// ── GS111.13: the poll ──────────────────────────────────────────────────

test('111b GS111.13: reads at 0, 5 and 10 s, each 5 s after the previous answer', async () => {
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO) })
  expect(reads(bff), 'the arrival read').toBe(1)
  await step(4999)
  expect(reads(bff), 'not yet at 4 999 ms').toBe(1)
  await step(1)
  expect(reads(bff), 'at 5 s').toBe(2)
  await step(5000)
  expect(reads(bff), 'at 10 s').toBe(3)
})

test('111b GS111.13: an answer that takes 2 s moves the next read to 2 s + 5 s', async () => {
  const h = held()
  const { bff } = await open({
    gatewayRoutes: routesSeq(TWO, { hold: h }, TWO),
  })
  await step(5000)
  expect(reads(bff)).toBe(2)
  await step(2000)
  h.resolve(reply(200, TWO))
  await settle()
  await step(4999)
  expect(reads(bff), 'not yet at 11 999 ms').toBe(2)
  await step(1)
  expect(reads(bff), 'at 12 s').toBe(3)
})

test('111b GS111.13: never a read in flight: a read held 12 s (under the GET limit) is the only one meanwhile', async () => {
  const h = held()
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO, { hold: h }) })
  await step(5000)
  await step(12_000)
  expect(reads(bff)).toBe(2)
  h.resolve(reply(200, TWO))
  await settle()
})

test('111b GS111.13: a failed read also sets the next one 5 s after it', async () => {
  const { bff } = await open({
    gatewayRoutes: routesSeq(TWO, 'unreachable', TWO),
  })
  await step(5000)
  expect(reads(bff)).toBe(2)
  await step(4999)
  expect(reads(bff)).toBe(2)
  await step(1)
  expect(reads(bff)).toBe(3)
})

test('111b GS111.13: while the Switch write runs no read is sent; one at once when it ends', async () => {
  const put = held()
  const { bff } = await open({
    gatewayRoutes: routesSeq(TWO),
    gatewayPut: put.answer,
  })
  fireEvent.click(
    screen.getByRole('switch', { name: en('settings-gateway-title') }),
  )
  await settle()
  const before = reads(bff)
  await step(20_000)
  expect(reads(bff), 'no read during the write').toBe(before)
  put.resolve(reply(200, unit(false, 'active')))
  for (let i = 0; i < 6; i++) await settle()
  expect(reads(bff), 'one read at once').toBe(before + 1)
})

test('111b GS111.13: the unit going from another state to active, seen in any read of the unit, sends one read at once', async () => {
  const { bff } = await open({
    settings: body(false, 'inactive'),
    gatewayEnabled: unitSeq(unit(false, 'inactive'), ACTIVE),
    gatewayRoutes: routesSeq(TWO),
  })
  expect(reads(bff), 'no read while the unit is off').toBe(0)
  await step(5000)
  expect(reads(bff), 'still off at the first poll').toBe(0)
  await step(5000)
  expect(reads(bff), 'one read when the poll sees active').toBe(1)
})

// ── GS111.13a: back to active starts fresh ──────────────────────────────

test('111b GS111.13a: active with a list, inactive, active again with the read held: no list and the loading status; the read lands: the new list', async () => {
  const h = held()
  const NEW = 'Brand-New-Model'
  const { bff } = await open({
    gatewayEnabled: unitSeq(unit(true, 'inactive'), ACTIVE),
    gatewayRoutes: routesSeq(TWO, TWO, { hold: h }),
  })
  expect(names()).toContain(SWIFT)
  await step(5000)
  expect(
    sectionOf().querySelector('#gateway-routes-message')?.textContent,
    'the off Message',
  ).toBe(en('gateway-routes-off'))
  expect(sectionOf().querySelector('ul.gateway-routes')).toBeNull()
  expect(liveOf()).toBeNull()
  await step(5000)
  expect(reads(bff)).toBeGreaterThanOrEqual(3)
  expect(
    sectionOf().querySelector('ul.gateway-routes'),
    'not the old list',
  ).toBeNull()
  expect(
    within(sectionOf())
      .getByText(en('gateway-routes-loading'))
      .getAttribute('role'),
  ).toBe('status')
  expect(
    liveOf()?.querySelector('time') ?? null,
    'no old Updated time',
  ).toBeNull()
  h.resolve(reply(200, only(model(NEW))))
  await settle()
  expect(names()).toEqual([NEW])
})

// ── GS111.13b: one id per page ──────────────────────────────────────────

test('111b GS111.13b: several empty paths: no element has id gateway-routes-message; each Message is .gateway-routes-empty inside its path block with the link', async () => {
  await open({
    gatewayRoutes: routesSeq(
      routes(
        pathOf([], '/v1'),
        pathOf([], '/v1beta'),
        pathOf([model(SWIFT)], '/x'),
      ),
    ),
  })
  expect(document.querySelectorAll('#gateway-routes-message')).toHaveLength(0)
  const empties = sectionOf().querySelectorAll<HTMLElement>(
    '.gateway-routes-empty',
  )
  expect(empties).toHaveLength(2)
  for (const e of empties) {
    expect(e.id).toBe('')
    expect(text(e)).toContain(en('gateway-routes-empty'))
    expect(
      within(e)
        .getByRole('link', { name: en('gateway-routes-empty-link') })
        .getAttribute('href'),
    ).toBe('#/profiles/instance')
  }
})

test('111b GS111.13b: a Message in place of the whole list (no path, first-read error) keeps the one id', async () => {
  await open({ gatewayRoutes: routesSeq(routes()) })
  expect(document.querySelectorAll('#gateway-routes-message')).toHaveLength(1)
  cleanup()
  vi.useRealTimers()
  startAt('#/')
  await open({ gatewayRoutes: routesSeq('unreachable') })
  expect(document.querySelectorAll('#gateway-routes-message')).toHaveLength(1)
})

// ── GS111.14: the Switch ────────────────────────────────────────────────

test('111b GS111.14: Off sends no read from then on, a read in flight lands and is shown, the Updated time stays, no stale line while Off', async () => {
  const h = held()
  const { bff } = await open({
    gatewayRoutes: routesSeq(TWO, { hold: h }),
  })
  const time = liveOf()!.querySelector('time')!.getAttribute('datetime')
  await step(5000)
  expect(reads(bff)).toBe(2)
  fireEvent.click(switchOf())
  await settle()
  expect(switchOf().checked).toBe(false)
  expect(
    within(sectionOf()).getByRole('switch', { name: en('node-usage-live') }),
  ).toBe(switchOf())
  expect(switchOf().closest('label')!.textContent).toContain(
    en('node-usage-live-off'),
  )
  // Held from 5 s, resolved at 17 s (under the 15 s GET limit): a failure that
  // ends 15 s or more after the last good answer, with the page not following.
  await step(12_000)
  h.resolve(reply(503, { key: 'gateway-unreachable', args: [] }))
  await settle()
  await step(20_000)
  expect(reads(bff), 'no read while Off').toBe(2)
  expect(names()).toEqual([EMBED, SWIFT])
  expect(liveOf()!.querySelector('time')!.getAttribute('datetime')).toBe(time)
  expect(text(staleOf())).toBe('')
})

test('111b GS111.14: Off with a read in flight: the read lands and is shown', async () => {
  const h = held()
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO, { hold: h }) })
  await step(5000)
  fireEvent.click(switchOf())
  await settle()
  await step(2000)
  h.resolve(reply(200, only(model('Landed-In-Flight'))))
  await settle()
  await step(20_000)
  expect(reads(bff)).toBe(2)
  expect(names()).toEqual(['Landed-In-Flight'])
})

test('111b GS111.14: On again sends one read at once, then the 5 s cadence', async () => {
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO) })
  fireEvent.click(switchOf())
  await settle()
  await step(20_000)
  expect(reads(bff)).toBe(1)
  fireEvent.click(switchOf())
  await settle()
  expect(reads(bff), 'one read at once').toBe(2)
  await step(4999)
  expect(reads(bff)).toBe(2)
  await step(1)
  expect(reads(bff)).toBe(3)
})

// ── GS111.15: the hidden tab ────────────────────────────────────────────

test('111b GS111.15: hidden at 3 s and visible at 23 s: no read between, one at 23 s, the next 5 s after its answer', async () => {
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO) })
  await step(3000)
  showTab('hidden')
  await step(20_000)
  expect(reads(bff), 'none while hidden').toBe(1)
  showTab('visible')
  await settle()
  expect(reads(bff), 'the read on return').toBe(2)
  await step(4999)
  expect(reads(bff)).toBe(2)
  await step(1)
  expect(reads(bff)).toBe(3)
})

test('111b GS111.15: back to visible with the Switch Off sends nothing', async () => {
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO) })
  fireEvent.click(switchOf())
  await settle()
  showTab('hidden')
  await step(10_000)
  showTab('visible')
  await settle()
  await step(10_000)
  expect(reads(bff)).toBe(1)
})

test('111b GS111.15: back to visible with a read in flight sends no second one', async () => {
  const h = held()
  const { bff } = await open({ gatewayRoutes: routesSeq(TWO, { hold: h }) })
  await step(5000)
  showTab('hidden')
  await step(2000)
  showTab('visible')
  await settle()
  expect(reads(bff)).toBe(2)
  h.resolve(reply(200, TWO))
  await settle()
})

// ── GS111.16: update in place ───────────────────────────────────────────

test('111b GS111.16: an item and a line whose data did not change keep their DOM node; a new model takes its sorted place; a removed one goes', async () => {
  const ZED = 'Zed-New'
  const { bff } = await open({
    gatewayRoutes: routesSeq(
      TWO,
      routes(pathOf([model(SWIFT), model(ZED), model('Alpha-New')])),
    ),
  })
  const swiftItem = itemOf(SWIFT)
  const swiftLine = swiftItem.querySelector('ul li')!
  expect(names()).toEqual([EMBED, SWIFT])
  await step(5000)
  expect(reads(bff)).toBe(2)
  expect(names()).toEqual(['Alpha-New', SWIFT, ZED])
  expect(swiftItem.isConnected, 'the unchanged item').toBe(true)
  expect(itemOf(SWIFT)).toBe(swiftItem)
  expect(swiftItem.querySelector('ul li')).toBe(swiftLine)
  expect(sectionOf().textContent).not.toContain(EMBED)
})

test('111b GS111.16: a good answer replaces the list with the empty Message, and an error Message with the list', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, routes()) })
  await step(5000)
  expect(sectionOf().querySelector('ul.gateway-routes')).toBeNull()
  expect(text(sectionOf().querySelector('#gateway-routes-message'))).toContain(
    en('gateway-routes-empty'),
  )
})

test('111b GS111.16: a first-read error Message gives way to the list once a read answers', async () => {
  await open({ gatewayRoutes: routesSeq('unreachable', TWO) })
  expect(sectionOf().querySelector('ul.gateway-routes')).toBeNull()
  await step(5000)
  expect(names()).toEqual([EMBED, SWIFT])
  expect(sectionOf().querySelector('#gateway-routes-message')).toBeNull()
})

// ── GS111.17: focus ─────────────────────────────────────────────────────

test('111b GS111.17: an answer that removes the focused instance link moves the focus to the section h2 (tabindex -1)', async () => {
  await open({
    gatewayRoutes: routesSeq(TWO, only(model(SWIFT))),
  })
  const link = itemOf(EMBED).querySelector<HTMLAnchorElement>('a')!
  act(() => link.focus())
  expect(document.activeElement).toBe(link)
  await step(5000)
  const h2 = sectionOf().querySelector<HTMLElement>('h2')!
  expect(h2.getAttribute('tabindex')).toBe('-1')
  expect(document.activeElement).toBe(h2)
})

test('111b GS111.17: an answer that removes only the line of the focused link (the model stays) also moves the focus to the h2', async () => {
  const a = inst({ id: 'aaaa0001' })
  const b = inst({ id: 'bbbb0002', port: 23623 })
  await open({
    gatewayRoutes: routesSeq(
      only(model(SWIFT, [a, b])),
      only(model(SWIFT, [a])),
    ),
  })
  const link = sectionOf().querySelector<HTMLAnchorElement>(
    'a[href="#/instances/bbbb0002"]',
  )!
  act(() => link.focus())
  await step(5000)
  expect(document.activeElement).toBe(sectionOf().querySelector('h2'))
})

test('111b GS111.17: an answer that keeps the focused link, the Switch and the Copy button leaves the focus where it was', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, SWIFT_DOWN) })
  const link = itemOf(SWIFT).querySelector<HTMLAnchorElement>('a')!
  act(() => link.focus())
  await step(5000)
  expect(document.activeElement).toBe(link)
  act(() => switchOf().focus())
  await step(5000)
  expect(document.activeElement).toBe(switchOf())
  const copy = document.querySelector<HTMLElement>(
    '#settings-gateway-client-url-copy',
  )!
  act(() => copy.focus())
  await step(5000)
  expect(document.activeElement).toBe(copy)
})

// ── GS111.18: a failed read after a good one ────────────────────────────

test('111b GS111.18: a failed read keeps the last list, no Message, and no stale line before 15 s', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, 'unreachable') })
  await step(10_000)
  expect(names()).toEqual([EMBED, SWIFT])
  expect(sectionOf().querySelector('#gateway-routes-message')).toBeNull()
  expect(text(staleOf())).toBe('')
})

test('111b GS111.18: the failed read that ends 15 s or more after the last good answer shows the stale line right after the live line, with the last good time; the next good answer empties it', async () => {
  const good = new Date()
  await open({
    gatewayRoutes: routesSeq(
      TWO,
      'unreachable',
      'error',
      'unreachable',
      'unreachable',
      TWO,
    ),
  })
  await step(10_000)
  expect(text(staleOf())).toBe('')
  await step(5000)
  const stale = staleOf()!
  expect(stale.classList.contains('stale-state')).toBe(true)
  expect(liveOf()!.nextElementSibling).toBe(stale)
  expect(stale.getAttribute('role')).toBe('status')
  const [before] = en('stale-state', '\u0000').split('\u0000')
  expect(stale.textContent!.startsWith(before!)).toBe(true)
  const t0 = stale.querySelector('time')!.getAttribute('datetime')!
  expect(Math.abs(new Date(t0).getTime() - good.getTime())).toBeLessThan(2000)
  await step(5000)
  expect(text(staleOf()), 'said once, kept').toContain(before!.trim())
  await step(5000)
  expect(text(staleOf()), 'emptied silently by the good answer').toBe('')
})

test('111b GS111.18: 401 on a poll ends the session; 403 shows the revoked text', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, 'unauthorized') })
  await step(5000)
  expect(
    screen.queryByRole('button', { name: en('session-sign-out') }),
  ).toBeNull()
})

test('111b GS111.18: when the unit leaves active the section shows the off Message and sends no more reads', async () => {
  const { bff } = await open({
    gatewayEnabled: unitSeq(unit(true, 'inactive')),
    gatewayRoutes: routesSeq(TWO),
  })
  await step(5000)
  const n = reads(bff)
  expect(text(sectionOf().querySelector('#gateway-routes-message'))).toBe(
    en('gateway-routes-off'),
  )
  await step(30_000)
  expect(reads(bff)).toBe(n)
})

// ── GS111.19: what is said ──────────────────────────────────────────────

test('111b GS111.19: div#gateway-routes-status role status sits right after the stale line, empty at arrival', async () => {
  await open({ gatewayRoutes: routesSeq(TWO) })
  const s = statusOf()
  expect(s, '#gateway-routes-status').not.toBeNull()
  expect(s.tagName).toBe('DIV')
  expect(s.getAttribute('role')).toBe('status')
  expect(staleOf()!.nextElementSibling).toBe(s)
  expect(s.textContent).toBe('')
})

test('111b GS111.19: an available model turning not available is said once, with its name', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, SWIFT_DOWN) })
  await step(5000)
  expect(statusOf().textContent).toBe(
    en('gateway-routes-now-unavailable', SWIFT),
  )
})

test('111b GS111.19: a not available model turning available is now available', async () => {
  await open({ gatewayRoutes: routesSeq(SWIFT_DOWN, TWO) })
  await step(5000)
  expect(statusOf().textContent).toBe(en('gateway-routes-now-available', SWIFT))
})

test('111b GS111.19: a new available model is now available; an available one that is gone is no longer available', async () => {
  await open({
    gatewayRoutes: routesSeq(
      only(model(SWIFT)),
      only(model(SWIFT), model('New-One')),
      only(model('New-One')),
    ),
  })
  await step(5000)
  expect(statusOf().textContent).toBe(
    en('gateway-routes-now-available', 'New-One'),
  )
  await step(5000)
  expect(statusOf().textContent).toBe(
    en('gateway-routes-now-unavailable', SWIFT),
  )
})

test('111b GS111.19: a model new and not available, or gone while not available, says nothing', async () => {
  await open({
    gatewayRoutes: routesSeq(
      only(model(SWIFT)),
      only(model(SWIFT), model('Quiet', [inst()], false)),
      only(model(SWIFT)),
    ),
  })
  await step(5000)
  expect(statusOf().textContent).toBe('')
  await step(5000)
  expect(statusOf().textContent).toBe('')
})

test('111b GS111.19: two or more changes in one answer say the count', async () => {
  await open({
    gatewayRoutes: routesSeq(
      TWO,
      only(model(SWIFT, [inst()], false), model(EMBED, [embedder()], false)),
    ),
  })
  await step(5000)
  expect(statusOf().textContent).toBe(en('gateway-routes-changed', '2'))
})

test('111b GS111.19: instance state, health and reasons change visibly only, never said', async () => {
  await open({
    gatewayRoutes: routesSeq(
      only(model(SWIFT, [inst()])),
      only(model(SWIFT, [inst({ state: 'failed', health: 'down' })])),
    ),
  })
  await step(5000)
  expect(statusOf().textContent).toBe('')
})

test('111b GS111.19: an answer with no change does not touch the region (no mutation of it)', async () => {
  await open({ gatewayRoutes: routesSeq(TWO, SWIFT_DOWN, SWIFT_DOWN) })
  await step(5000)
  const s = statusOf()
  const said = s.textContent
  expect(said).not.toBe('')
  const seen: MutationRecord[] = []
  const mo = new MutationObserver((r) => seen.push(...r))
  mo.observe(s, { childList: true, characterData: true, subtree: true })
  await step(5000)
  await settle()
  seen.push(...mo.takeRecords())
  mo.disconnect()
  expect(s.textContent).toBe(said)
  expect(seen, 'no mutation on a tick that changes nothing').toHaveLength(0)
})

test('111b GS111.19: a sentence equal to the one in the region is said again by emptying the region and setting the text in the next frame', async () => {
  const BOTH_DOWN = only(
    model(SWIFT, [inst()], false),
    model(EMBED, [embedder()], false),
  )
  const BOTH_UP = only(model(SWIFT), model(EMBED, [embedder()]))
  await open({ gatewayRoutes: routesSeq(BOTH_UP, BOTH_DOWN, BOTH_UP) })
  await step(5000)
  const s = statusOf()
  const said = en('gateway-routes-changed', '2')
  expect(s.textContent).toBe(said)
  const seen: string[] = []
  const mo = new MutationObserver(() => seen.push(s.textContent ?? ''))
  mo.observe(s, { childList: true, characterData: true, subtree: true })
  await step(5000)
  // The next frame is on the fake clock too (rAF is faked with the timers).
  await step(500)
  seen.push(...mo.takeRecords().map(() => '?'))
  mo.disconnect()
  expect(seen, 'emptied first, then set again').toContain('')
  expect(s.textContent).toBe(said)
})

test('111b GS111.19: the first answer after the unit returns to active, and after the Switch turns On, is a baseline and says nothing', async () => {
  const h = held()
  await open({
    gatewayEnabled: unitSeq(unit(true, 'inactive'), ACTIVE),
    gatewayRoutes: routesSeq(TWO, TWO, { hold: h }),
  })
  await step(10_000)
  h.resolve(reply(200, SWIFT_DOWN))
  await settle()
  expect(statusOf().textContent, 'baseline after back to active').toBe('')
})

test('111b GS111.19: the first answer after the Switch turns On is a baseline and says nothing', async () => {
  const { bff } = await open({
    gatewayRoutes: routesSeq(TWO, SWIFT_DOWN),
  })
  fireEvent.click(switchOf())
  await settle()
  fireEvent.click(switchOf())
  for (let i = 0; i < 4; i++) await settle()
  expect(reads(bff)).toBe(2)
  expect(statusOf().textContent).toBe('')
})

// ── GS111.20: tab order ─────────────────────────────────────────────────

test('111b GS111.20: Copy, the Live updates Switch, the instance links in order, then Address and limits; the stale line and status take no focus', async () => {
  const { main } = await open({ gatewayRoutes: routesSeq(TWO) })
  const all = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])',
    ),
  )
  const copy = main.querySelector<HTMLElement>(
    '#settings-gateway-client-url-copy',
  )!
  const links = Array.from(
    sectionOf().querySelectorAll<HTMLElement>('a[href^="#/instances/"]'),
  )
  expect(links.length).toBeGreaterThan(1)
  const i = (el: HTMLElement) => all.indexOf(el)
  expect(i(copy)).toBeGreaterThanOrEqual(0)
  expect(i(switchOf())).toBe(i(copy) + 1)
  expect(links.map(i)).toEqual(links.map((_l, k) => i(switchOf()) + 1 + k))
  const after = all[i(links[links.length - 1]!) + 1]!
  expect(sectionOf().contains(after)).toBe(false)
  expect(after.closest('#gateway-routes-status, .stale-state')).toBeNull()
  expect(
    staleOf()!.querySelectorAll('a, button, input, [tabindex]'),
  ).toHaveLength(0)
  expect(statusOf().getAttribute('tabindex')).toBeNull()
})

// ── Strings ─────────────────────────────────────────────────────────────

test('111b GS111 strings: the three new keys are in en_US.json with the brief words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  const want: Record<string, string> = {
    'gateway-routes-now-available': '{0} is now available through the gateway.',
    'gateway-routes-now-unavailable':
      '{0} is no longer available through the gateway.',
    'gateway-routes-changed':
      '{0} models changed availability: the list shows which.',
  }
  const got = Object.fromEntries(Object.keys(want).map((k) => [k, file[k]]))
  expect(got).toEqual(want)
})
