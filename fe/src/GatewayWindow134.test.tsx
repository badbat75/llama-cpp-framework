// fe/src/GatewayWindow134.test.tsx
// Brief 134 (fe/briefs/134-traffic-window.md), slice LT5 with LT7: the live
// traffic in a window of its own, the link that opens it, and the window
// keeping the session. "134 LT134.n" is the brief's criterion n. The tree, the
// stream and the waves in the window are the suites of briefs 111 and 132;
// geometry, wrapping and the bar's height are the UX check's.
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
  navigate,
  reply,
  SETTINGS,
  shownText,
  startAt,
  stubDialog,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import { showTab, signIn } from './test/logWindow.ts'
import { fakeStream, trafficEvent } from './test/stream.ts'

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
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

// ── Fixtures ────────────────────────────────────────────────────────────

const CHAT = '/v1/chat/completions'
const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const ID = '0f902a3d'

const BODY = {
  paths: [
    {
      path: '/v1',
      endpoints: [CHAT],
      answeredByGateway: [],
      models: [
        {
          name: SWIFT,
          available: true,
          instances: [
            {
              id: ID,
              engine: 'strata',
              label: null,
              port: 23622,
              state: 'active',
              health: 'up',
              listed: true,
              routed: true,
              startable: false,
              switching: null,
              endpoints: [CHAT],
              service: `strata@${ID}`,
            },
          ],
        },
      ],
    },
  ],
}
const NO_MODEL = { paths: [{ ...BODY.paths[0]!, models: [] }] }

const BUSY = {
  traffic: [
    {
      path: CHAT,
      model: SWIFT,
      engine: 'strata',
      id: ID,
      queued: 0,
      receiving: 0,
      held: 0,
      reading: 0,
      working: 0,
      answering: 1,
      sent: 1,
      answered: 0,
    },
  ],
  engines: [
    {
      engine: 'strata',
      id: ID,
      model: SWIFT,
      readingRate: null,
      answeringRate: 41.8,
      lastReadingRate: null,
      lastAnsweringRate: null,
    },
  ],
}

const unit = (state: string, installed = true) => ({
  installed,
  enabled: state !== 'inactive',
  state,
})
const ON: SettingsBody = { ...SETTINGS, gateway: unit('active') }

const refused = (status: number, key: string) =>
  reply(status, { key, args: [] })
const unreachable = () => refused(503, 'gateway-unreachable')
const ended = () => refused(401, 'session-required')
const revoked = () => refused(403, 'session-not-administrator')

// ── Helpers ─────────────────────────────────────────────────────────────

/** A turn of the real event loop, taken before any clock is faked. */
const realTurn = globalThis.setImmediate
async function flush() {
  for (let i = 0; i < 20; i++)
    await act(async () => {
      await new Promise((r) => realTurn(r))
    })
}

async function tick(ms: number) {
  for (let left = ms; left > 0; left -= 10_000) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(10_000, left))
    })
    await flush()
  }
}
const MIN = 60_000

type Wire = BffOptions & {
  /** What the n-th renewal (from 1) answers: GET /api/logs/gateway. */
  renewal?: (n: number) => Response | Promise<Response>
}

/** The fake bff with the renewal's route, every path asked in `seen`. */
function wire({ renewal, ...options }: Wire = {}) {
  const streams: ReturnType<typeof fakeStream>[] = []
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, BODY),
    gatewayTraffic: (init) => {
      const s = fakeStream()
      streams.push(s)
      return s.respond(init)
    },
    ...options,
  })
  const inner = bff.fetch
  const seen: string[] = []
  let renewals = 0
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      seen.push(path)
      if (path.split('?')[0] !== '/api/logs/gateway') return inner(input, init)
      renewals += 1
      return Promise.resolve(renewal?.(renewals) ?? reply(200, { lines: [] }))
    }),
  )
  const count = (path: string) =>
    seen.filter((p) => p.split('?')[0] === path).length
  return {
    seen,
    streams,
    routes: () => count('/api/gateway/routes'),
    traffic: () => count('/api/gateway/traffic'),
    enabled: () => count('/api/gateway/enabled'),
    renewals: () => count('/api/logs/gateway'),
  }
}

/** The window on a fake clock from before the render. */
async function arrive(options: Wire = {}) {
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
  vi.setSystemTime(new Date('2026-12-23T10:00:00Z'))
  startAt('#/traffic')
  const w = wire(options)
  render(<App />)
  await flush()
  await flush()
  return w
}

/** The same with the tree on screen. */
async function shown(options: Wire = {}) {
  const w = await arrive(options)
  expect(tree(), 'the tree is on screen').not.toBeNull()
  return w
}

/** The window with a tree and one frame of numbers. */
async function busy(options: Wire = {}) {
  const w = await shown(options)
  expect(w.streams, 'the stream is open').not.toHaveLength(0)
  w.streams.at(-1)!.send(trafficEvent(BUSY))
  await flush()
  await tick(250)
  expect(numbers(), 'the numbers are drawn').not.toHaveLength(0)
  return w
}

const main = () => screen.getByRole('main')
const tree = () => document.querySelector('div.gateway-tree')
const box = () => document.querySelector<HTMLElement>('div#gateway-routes')!
const bar = () => document.querySelector<HTMLElement>('div.traffic-bar')!
const note = () => document.querySelector<HTMLElement>('#gateway-traffic-note')!
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const message = () => document.querySelector('#gateway-routes-message')
const numbers = () =>
  Array.from(
    document.querySelectorAll(
      '.gateway-serving, .gateway-chips > span, .gateway-tree [data-state]',
    ),
  ).concat(
    Array.from(document.querySelectorAll('.gateway-leaf-speed')).filter(
      (e) => text(e) !== '',
    ),
  )
const liveSwitch = () =>
  document.querySelector<HTMLInputElement>('#gateway-routes-live')!
const signInButton = () =>
  within(main()).getByRole('button', { name: en('session-sign-in') })
const after = (a: Node, b: Node) =>
  Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
const tabStops = () =>
  Array.from(
    main().querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled]), select, textarea, [tabindex]:not([tabindex="-1"])',
    ),
  )

async function fire(event: () => unknown) {
  await act(async () => {
    event()
  })
  await flush()
}

// ── LT134.1, .2, .3: the link ───────────────────────────────────────────

async function settingsPage(options: Wire = {}) {
  const w = wire(options)
  startAt('#/settings/gateway')
  render(<App />)
  await screen.findByRole('switch', { name: en('settings-gateway-title') })
  await flush()
  return w
}

const trafficLink = () =>
  within(main()).getByRole('link', {
    name: new RegExp(
      `^${en('gateway-show-traffic')}\\s*${en('logs-opens-window').replace(/[()]/g, '\\$&')}$`,
    ),
  })

test('134 LT134.1: Show live traffic is a window link: #/traffic, target private-ai-traffic, the gateway menu’s icon, no rel', async () => {
  await settingsPage()
  const a = trafficLink()
  expect(a.getAttribute('href')).toBe('#/traffic')
  expect(a.getAttribute('target')).toBe('private-ai-traffic')
  expect(a.getAttribute('rel')).toBeNull()
  expect(a.classList.contains('instance-show-log')).toBe(true)
  const icons = a.querySelectorAll('svg[aria-hidden="true"]')
  expect(icons).toHaveLength(2)
  const nav = document.querySelector('#nav a[href="#/settings/gateway"] svg')!
  expect(icons[0]!.innerHTML).toBe(nav.innerHTML)
})

test('134 LT134.1: a plain click opens a 960 by 860 popup under that name and focuses it; a second click reuses the name', async () => {
  await settingsPage()
  const win = { focus: vi.fn() }
  const spy = vi.spyOn(window, 'open').mockReturnValue(win as unknown as Window)
  expect(fireEvent.click(trafficLink()), 'default prevented').toBe(false)
  fireEvent.click(trafficLink())
  expect(spy.mock.calls).toHaveLength(2)
  for (const [href, target, features] of spy.mock.calls) {
    expect(String(href)).toMatch(/#\/traffic$/)
    expect(target).toBe('private-ai-traffic')
    expect(features).toBe('popup,width=960,height=860')
  }
  expect(win.focus).toHaveBeenCalledTimes(2)
  expect(window.location.hash).toBe('#/settings/gateway')
})

test('134 LT134.1: a blocked popup, and a click with Ctrl, are left to the browser', async () => {
  await settingsPage()
  const spy = vi.spyOn(window, 'open').mockReturnValue(null)
  const a = trafficLink()
  expect(fireEvent.click(a, { ctrlKey: true })).toBe(true)
  expect(spy).not.toHaveBeenCalled()
  expect(fireEvent.click(a)).toBe(true)
  expect(spy).toHaveBeenCalledOnce()
})

test.each(['active', 'inactive', 'activating', 'failed'])(
  '134 LT134.2: with the unit %s the link stands in the Switch row, after the state and right before the log’s',
  async (state) => {
    await settingsPage({
      settings: { ...SETTINGS, gateway: unit(state) },
    })
    const row = main().querySelector('.gateway-switch')!
    const a = trafficLink()
    expect(a.parentElement).toBe(row)
    expect(a.nextElementSibling?.getAttribute('href')).toBe('#/logs/gateway')
    expect(a.previousElementSibling?.id).toBe('settings-gateway-state')
  },
)

test('134 LT134.2: not installed, or still loading: no link; a failed read: under the failure a p with it, then the log’s p', async () => {
  let resolve!: (r: Response) => void
  wire({ settings: () => new Promise<Response>((r) => (resolve = r)) })
  startAt('#/settings/gateway')
  render(<App />)
  await screen.findByText(en('settings-loading'))
  expect(main().querySelector('a[href="#/traffic"]')).toBeNull()
  await act(async () => resolve(refused(500, 'other')))
  await within(main()).findByRole('button', { name: en('read-again') })
  const a = trafficLink()
  expect(a.parentElement!.tagName).toBe('P')
  expect(
    a.parentElement!.nextElementSibling?.querySelector(
      'a[href="#/logs/gateway"]',
    ),
  ).not.toBeNull()
  cleanup()
  vi.unstubAllGlobals()
  const rows = { ...SETTINGS.settings }
  delete rows.gateway
  wire({
    settings: {
      ...SETTINGS,
      settings: rows,
      gateway: unit('inactive', false),
    },
  })
  startAt('#/settings/gateway')
  render(<App />)
  await screen.findByText(en('settings-gateway-not-installed'))
  expect(main().querySelector('a[href="#/traffic"]')).toBeNull()
})

test('134 LT134.3: with unsaved Address and limits the link opens the window: no Discard dialog, the edit stays', async () => {
  await settingsPage()
  const port = main().querySelector<HTMLInputElement>(
    'input[inputmode="numeric"]',
  )!
  expect(port.disabled).toBe(false)
  fireEvent.change(port, { target: { value: '4242' } })
  vi.spyOn(window, 'open').mockReturnValue({
    focus: vi.fn(),
  } as unknown as Window)
  expect(fireEvent.click(trafficLink())).toBe(false)
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(port.value).toBe('4242')
  expect(window.location.hash).toBe('#/settings/gateway')
})

// ── LT134.4, .5: the page it leaves ─────────────────────────────────────

test.each(['active', 'inactive', 'activating'])(
  '134 LT134.4: with the unit %s Settings > Gateway has no live traffic section and in 10 s asks no routes, stream or instances',
  async (state) => {
    vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
    const w = wire({ settings: { ...SETTINGS, gateway: unit(state) } })
    startAt('#/settings/gateway')
    render(<App />)
    await flush()
    await flush()
    expect(main().querySelector('#settings-gateway-switch')).not.toBeNull()
    await tick(10_000)
    expect(main().querySelector('#gateway-routes')).toBeNull()
    expect(main().querySelector('#gateway-routes-title')).toBeNull()
    expect(main().querySelector('#gateway-routes-live')).toBeNull()
    expect(w.routes()).toBe(0)
    expect(w.traffic()).toBe(0)
    // The nav's one read, at the shell's load: the page sends none of its own.
    expect(w.seen.filter((p) => p === '/api/instances')).toHaveLength(1)
  },
)

test('134 LT134.5: Tab: the Switch, Show live traffic, Show log, Copy', async () => {
  await settingsPage()
  expect(
    tabStops()
      .slice(0, 4)
      .map((e) => e.id || e.getAttribute('href')),
  ).toEqual([
    'settings-gateway-switch',
    '#/traffic',
    '#/logs/gateway',
    'settings-gateway-client-url-copy',
  ])
})

// ── LT134.6 to .10: the window ──────────────────────────────────────────

test('134 LT134.6: the window has no shell, one main, and asks only the session, the routes, the stream and the renewal', async () => {
  const w = await shown()
  await tick(12_000)
  expect(screen.getAllByRole('main')).toHaveLength(1)
  for (const s of [
    '.skip-link',
    '.banner',
    '#menu-button',
    '#nav',
    '.session',
    'footer',
  ])
    expect(document.querySelector(s), s).toBeNull()
  // 136 LT136.10: the speeds are read with the routes.
  expect([...new Set(w.seen)].sort()).toEqual([
    '/api/gateway/routes',
    '/api/gateway/speeds?range=5m&poll=1',
    '/api/gateway/traffic',
    '/api/logs/gateway',
    '/api/session',
  ])
})

test('134 LT134.7: the bar is first in main: the h1, focused, the document title, then Updated, Live updates and Animation', async () => {
  await shown()
  expect(main().firstElementChild).toBe(bar())
  expect(bar().classList.contains('logs-bar')).toBe(true)
  const h1 = within(main()).getByRole('heading', { level: 1 })
  expect(bar().contains(h1)).toBe(true)
  expect(h1.textContent).toBe(en('gateway-routes-title'))
  expect(document.activeElement).toBe(h1)
  expect(document.title).toBe(
    `${en('gateway-routes-title')} | Private AI Framework`,
  )
  const live = bar().querySelector('.gateway-routes-live')!
  expect(after(h1, live)).toBe(true)
  expect(live.querySelector('p time')).not.toBeNull()
  expect(live.querySelector('#gateway-routes-live')).not.toBeNull()
  expect(live.querySelector('#gateway-traffic-animation')).not.toBeNull()
})

test('134 LT134.7, LT134.12: the two Switches are there from the first paint, the box holding the loading status', async () => {
  await arrive({
    gatewayRoutes: () => new Promise<Response>(() => undefined),
  })
  expect(within(main()).getAllByRole('switch')).toHaveLength(2)
  expect(
    within(box()).getByText(en('gateway-routes-loading')).getAttribute('role'),
  ).toBe('status')
})

test('134 LT134.8: under the bar a strip with one status span, empty; a sentence comes with the warning icon before it', async () => {
  await shown({
    gatewayTraffic: () => refused(429, 'gateway-traffic-full'),
  })
  await tick(1000)
  const strip = bar().nextElementSibling!
  expect(strip.matches('div.logs-strip')).toBe(true)
  expect(note().parentElement).toBe(strip)
  expect(note().tagName).toBe('SPAN')
  expect(note().getAttribute('role')).toBe('status')
  expect(text(note())).toBe(en('api-gateway-traffic-full'))
  // Inside the span, as the log's strip has it: one row with the words.
  const icon = note().firstElementChild
  expect(icon?.matches('svg[aria-hidden="true"]')).toBe(true)
  expect(note().firstChild).toBe(icon)
  expect(strip.querySelector(':scope > svg')).toBeNull()
  expect(strip.querySelectorAll('[role="status"]')).toHaveLength(1)
})

test('134 LT134.9: the box is a focusable region named by the h1; its column holds the legend, the board, the speed note and the hint', async () => {
  await shown()
  expect(box().classList.contains('traffic-box')).toBe(true)
  expect(box().getAttribute('role')).toBe('region')
  expect(box().getAttribute('tabindex')).toBe('0')
  const h1 = within(main()).getByRole('heading', { level: 1 })
  expect(h1.id).not.toBe('')
  expect(box().getAttribute('aria-labelledby')).toBe(h1.id)
  expect(main().lastElementChild).toBe(box())
  const content = box().firstElementChild!
  expect(content.matches('div.traffic-content')).toBe(true)
  // 136 LT136.1: the speeds first.
  const parts = [
    'section#gateway-speeds',
    'ul.gateway-legend',
    'div.gateway-board',
    'p.muted:not(#gateway-routes-on-request-hint)',
    'p.muted#gateway-routes-on-request-hint',
  ].map((s) => content.querySelector(`:scope > ${s}`))
  expect(Array.from(content.children)).toEqual(parts)
  expect(text(parts[3])).toBe(en('gateway-traffic-note-speed'))
})

test('134 LT134.9: the sheet: the box fills and scrolls, the column is 80rem at most and centred, the live line at the bar’s end', () => {
  const rules = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  const decl = (selector: string, prop: string) =>
    rules
      .filter((r) => r.selector.split(',').some((s) => s.trim() === selector))
      .map((r) => declOf(r.body, prop))
      .filter((v) => v !== undefined)
      .at(-1)
  expect(decl('.traffic-box', 'flex')).toBe('1 1 auto')
  expect(decl('.traffic-box', 'min-height')).toBe('10rem')
  expect(decl('.traffic-box', 'overflow-y')).toBe('auto')
  expect(decl('.traffic-box', 'padding')).toBe('var(--space-3)')
  expect(decl('.traffic-content', 'max-width')).toBe('80rem')
  expect(decl('.traffic-content', 'margin-inline')).toBe('auto')
  expect(decl('.traffic-bar .gateway-routes-live', 'margin')).toBe('0 0 0 auto')
})

test('134 LT134.10: an instance’s link opens a new tab and says so, with the external-link icon after the words', async () => {
  await shown()
  const a = box().querySelector<HTMLAnchorElement>(
    `a[href="#/instances/${ID}"]`,
  )!
  expectNewTab(a)
  expect(shownText(a).trim()).toBe(en('instance-name-auto', 'strata', '23622'))
})

test('134 LT134.10, LT134.12: the empty Message’s link opens a new tab too, the message in the box with no board', async () => {
  await arrive({ gatewayRoutes: () => reply(200, NO_MODEL) })
  expect(message(), 'the Message').not.toBeNull()
  expect(box().contains(message())).toBe(true)
  expect(box().querySelector('.gateway-board, .gateway-legend')).toBeNull()
  expectNewTab(message()!.querySelector('a')!)
})

function expectNewTab(a: HTMLAnchorElement) {
  expect(a.getAttribute('target')).toBe('_blank')
  expect(a.getAttribute('rel')).toBe('noopener noreferrer')
  const hidden = a.querySelector('.visually-hidden')!
  expect(text(hidden)).toBe(en('gateway-traffic-opens-tab'))
  const icon = a.querySelector('svg[aria-hidden="true"]')!
  expect(icon).not.toBeNull()
  expect(after(hidden, icon)).toBe(true)
}

test('134 LT134.10: a frame and an answer keep the same box, so its scroll place', async () => {
  const w = await busy()
  const before = box()
  w.streams.at(-1)!.send(trafficEvent({ traffic: [], engines: [] }))
  await flush()
  await tick(6000)
  expect(box()).toBe(before)
})

// ── LT134.11, .13: off, starting, not installed ─────────────────────────

test.each<[string, () => Response | Promise<Response>, string]>([
  [
    'activating',
    () => reply(200, unit('activating')),
    'gateway-routes-starting',
  ],
  ['inactive', () => reply(200, unit('inactive')), 'gateway-routes-off'],
  ['failed', () => reply(200, unit('failed')), 'gateway-routes-off'],
  ['active', () => reply(200, unit('active')), 'api-gateway-unreachable'],
  [
    'unread',
    () => Promise.reject(new TypeError('offline')),
    'api-gateway-unreachable',
  ],
])(
  '134 LT134.11: 503 from the routes and the unit %s: one read of the unit, then %s, and the poll goes on',
  async (_, answer, key) => {
    const w = await arrive({
      gatewayRoutes: unreachable,
      gatewayEnabled: answer,
    })
    expect(w.enabled()).toBe(1)
    expect(text(message())).toBe(
      key === 'gateway-routes-off' ? offMessage() : en(key),
    )
    expect(w.traffic()).toBe(0)
    await tick(5000)
    expect(w.routes()).toBe(2)
  },
)

test('134 LT134.11: nothing is shown before the unit is read', async () => {
  await arrive({
    gatewayRoutes: unreachable,
    gatewayEnabled: () => new Promise<Response>(() => undefined),
  })
  expect(within(main()).getAllByRole('switch')).toHaveLength(2)
  expect(message()).toBeNull()
})

test('134 LT134.11: a tree gives way at once when the gateway stops, the stream closes, Updated goes; started again the window fills itself and says nothing', async () => {
  let on = true
  const w = await busy({
    gatewayRoutes: () => (on ? reply(200, BODY) : unreachable()),
    gatewayEnabled: () => reply(200, unit('inactive')),
  })
  on = false
  await tick(5000)
  expect(text(message())).toBe(offMessage())
  expect(tree()).toBeNull()
  expect(w.streams.at(-1)!.closed).toBe(true)
  expect(bar().querySelector('time')).toBeNull()
  on = true
  await tick(5000)
  expect(tree()).not.toBeNull()
  expect(w.traffic()).toBe(2)
  expect(text(document.querySelector('#gateway-routes-status'))).toBe('')
})

/** The off Message: the sentence, then the link to the gateway's settings. */
const offMessage = () =>
  `${en('gateway-routes-off')} ${en('gateway-traffic-open-settings')} ${en('gateway-traffic-opens-tab')}`

async function expectNotInstalled(w: ReturnType<typeof wire>) {
  expect(document.body.textContent).toContain(
    en('gateway-traffic-not-installed'),
  )
  expect(within(main()).getByRole('heading', { level: 1 }).textContent).toBe(
    en('gateway-routes-title'),
  )
  expect(within(main()).queryByRole('switch')).toBeNull()
  expect(
    within(main())
      .getByRole('link', { name: en('not-found-home') })
      .getAttribute('href'),
  ).toBe('#/')
  const asked = w.seen.length
  await tick(12 * MIN)
  expect(w.seen.slice(asked), 'no further request').toEqual([])
}

test('134 LT134.13: the unit not installed: the h1 alone, the words and the link home', async () => {
  const w = await arrive({
    gatewayRoutes: unreachable,
    gatewayEnabled: () => reply(200, unit('inactive', false)),
  })
  await expectNotInstalled(w)
})

test('134 LT134.13, LT134.17.d: 422 gateway-not-installed from the poll: the same, and no renewal any more', async () => {
  const w = await arrive({
    gatewayRoutes: () => refused(422, 'gateway-not-installed'),
  })
  await expectNotInstalled(w)
})

test('134 LT134.14: Live updates Off ends the poll, the stream and the reads of the unit', async () => {
  const w = await arrive({
    gatewayRoutes: unreachable,
    gatewayEnabled: () => reply(200, unit('inactive')),
  })
  expect(w.enabled()).toBe(1)
  await act(async () => fireEvent.click(liveSwitch()))
  await flush()
  const asked = w.seen.length
  await tick(12 * MIN)
  expect(w.seen.slice(asked)).toEqual([])
})

test('134 LT134.14, LT134.17.d: leaving the address ends the poll, the stream and the renewal', async () => {
  const w = await busy()
  await act(async () => navigate('#/'))
  await flush()
  await flush()
  expect(w.streams.at(-1)!.closed).toBe(true)
  const [routes, renewals] = [w.routes(), w.renewals()]
  await tick(12 * MIN)
  expect(w.routes()).toBe(routes)
  expect(w.renewals()).toBe(renewals)
})

// ── LT134.15: the session ends ──────────────────────────────────────────

test.each(['the poll', 'the renewal'])(
  '134 LT134.15, LT134.17.d, .f: 401 to %s with a tree: the tree and Updated stay, the numbers go at once, everything stops, the strip offers Sign in',
  async (which) => {
    let over = false
    const w = await busy({
      gatewayRoutes: () =>
        over && which === 'the poll' ? ended() : reply(200, BODY),
      renewal: () =>
        over && which === 'the renewal' ? ended() : reply(200, { lines: [] }),
    })
    const updated = bar().querySelector('time')!.getAttribute('datetime')
    const focused = document.activeElement
    over = true
    await tick(which === 'the poll' ? 5000 : 5 * MIN)
    expect(text(note())).toBe(en('gateway-traffic-session-ended'))
    expect(tree(), 'the tree stays').not.toBeNull()
    expect(numbers()).toEqual([])
    expect(bar().querySelector('time')).not.toBeNull()
    if (which === 'the poll')
      expect(bar().querySelector('time')!.getAttribute('datetime')).toBe(
        updated,
      )
    const button = signInButton()
    expect(button.classList.contains('secondary')).toBe(true)
    expect(button.closest('.logs-strip')).not.toBeNull()
    expect(document.activeElement).toBe(focused)
    expect(w.streams.at(-1)!.closed).toBe(true)
    const asked = w.seen.length
    await tick(12 * MIN)
    expect(w.seen.slice(asked)).toEqual([])
  },
)

test('134 LT134.19: with the session ended, Tab: Live updates, Animation, Sign in, the box, the links', async () => {
  let over = false
  await shown({
    gatewayRoutes: () => (over ? ended() : reply(200, BODY)),
  })
  over = true
  await tick(5000)
  // 135 LT135.7: Collapse all first, the path's button before its link.
  expect(tabStops()).toEqual([
    document.querySelector('#gateway-traffic-fold'),
    liveSwitch(),
    document.querySelector('#gateway-traffic-animation'),
    signInButton(),
    box(),
    // 136 LT136.12: Speed history before the tree.
    box().querySelector('#gateway-speeds a[href="#/speeds"]'),
    box().querySelector('h2 button'),
    box().querySelector('.gateway-tree a'),
  ])
})

test.each(['the routes', 'the renewal'])(
  '134 LT134.15, LT134.17.f: 401 to %s with no tree: the whole sign-in page, and after it this window',
  async (which) => {
    let over = true
    await arrive({
      gatewayRoutes: () =>
        which === 'the routes'
          ? over
            ? ended()
            : reply(200, BODY)
          : over
            ? new Promise<Response>(() => undefined)
            : reply(200, BODY),
      renewal: () =>
        over && which === 'the renewal' ? ended() : reply(200, { lines: [] }),
    })
    expect(
      screen.getByRole('heading', { level: 1, name: en('signin-title') }),
    ).not.toBeNull()
    over = false
    await act(async () => signIn(main()))
    await flush()
    await flush()
    expect(window.location.hash).toBe('#/traffic')
    expect(tree()).not.toBeNull()
  },
)

// ── LT134.16: going on ──────────────────────────────────────────────────

/** The window with its session ended; `back()` signs the browser in again. */
async function sessionOver() {
  let over = false
  const w = await busy({
    gatewayRoutes: () => (over ? ended() : reply(200, BODY)),
  })
  over = true
  await tick(5000)
  expect(text(note())).toBe(en('gateway-traffic-session-ended'))
  return Object.assign(w, {
    back: () => {
      over = false
    },
  })
}

test('134 LT134.16: after the dialog’s sign-in the strip empties, the routes are read at once, one stream opens, the renewal starts again, the h1 is focused', async () => {
  const w = await sessionOver()
  const [routes, traffic, renewals] = [w.routes(), w.traffic(), w.renewals()]
  w.back()
  await fire(() => fireEvent.click(signInButton()))
  await act(async () => signIn(screen.getByRole('dialog')))
  await flush()
  await flush()
  expect(text(note())).toBe('')
  // The strip's Sign in is gone: the tree's buttons (brief 135) are all.
  expect(within(main()).getAllByRole('button')).toEqual([
    document.querySelector('#gateway-traffic-fold'),
    box().querySelector('h2 > button'),
  ])
  expect(w.routes()).toBe(routes + 1)
  expect(w.traffic()).toBe(traffic + 1)
  // Its 5 minutes start again: at most one renewal with the sign-in, then one
  // at their end.
  const then = w.renewals()
  expect(then - renewals).toBeLessThanOrEqual(1)
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
  await tick(5 * MIN)
  expect(w.renewals()).toBe(then + 1)
})

test('134 LT134.16: Cancel leaves all as before, the focus on the button', async () => {
  const w = await sessionOver()
  const button = signInButton()
  button.focus()
  await fire(() => fireEvent.click(button))
  const dialog = screen.getByRole('dialog')
  const asked = w.seen.length
  await fire(() =>
    fireEvent.click(
      within(dialog).getByRole('button', { name: en('signin-cancel') }),
    ),
  )
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(text(note())).toBe(en('gateway-traffic-session-ended'))
  expect(document.activeElement).toBe(signInButton())
  expect(w.seen.slice(asked)).not.toContain('/api/gateway/routes')
})

test('134 LT134.16: a good focus read while the dialog is open takes its opener away: Cancel leaves the focus on the h1', async () => {
  const w = await sessionOver()
  const button = signInButton()
  button.focus()
  await fire(() => fireEvent.click(button))
  w.back()
  await fire(() => window.dispatchEvent(new Event('focus')))
  await flush()
  expect(button.isConnected, 'the opener is gone').toBe(false)
  await fire(() =>
    fireEvent.click(
      within(screen.getByRole('dialog')).getByRole('button', {
        name: en('signin-cancel'),
      }),
    ),
  )
  expect(screen.queryByRole('dialog')).toBeNull()
  expect(document.activeElement).toBe(
    within(main()).getByRole('heading', { level: 1 }),
  )
})

test.each<[string, () => Response, string]>([
  ['off', () => refused(503, 'gateway-unreachable'), 'inactive'],
  ['starting', () => refused(503, 'gateway-unreachable'), 'activating'],
  ['not installed', () => refused(422, 'gateway-not-installed'), 'active'],
])(
  '134 LT134.10: a focused row link taken away because the gateway is %s: the focus goes to the h1, not the body',
  async (_, gone, state) => {
    let on = true
    await shown({
      gatewayRoutes: () => (on ? reply(200, BODY) : gone()),
      gatewayEnabled: () => reply(200, unit(state)),
    })
    const link = document.querySelector<HTMLElement>('li.gateway-leaf a')!
    link.focus()
    expect(document.activeElement).toBe(link)
    on = false
    await tick(5000)
    await flush()
    expect(tree(), 'the tree is gone').toBeNull()
    expect(document.activeElement).toBe(
      within(main()).getByRole('heading', { level: 1 }),
    )
  },
)

test.each<[string, () => void]>([
  ['getting the focus', () => window.dispatchEvent(new Event('focus'))],
  ['becoming visible', () => showTab('visible')],
])(
  '134 LT134.16: the window %s while the strip asks reads the routes once: 401 changes nothing, a good one goes on without moving the focus',
  async (_, happen) => {
    const w = await sessionOver()
    const routes = w.routes()
    await fire(happen)
    expect(w.routes()).toBe(routes + 1)
    expect(text(note())).toBe(en('gateway-traffic-session-ended'))
    w.back()
    const renewals = w.renewals()
    const focused = document.activeElement
    await fire(happen)
    await flush()
    expect(w.routes()).toBe(routes + 2)
    expect(text(note())).toBe('')
    expect(w.streams.at(-1)!.closed).toBe(false)
    expect(document.activeElement).toBe(focused)
    await tick(5 * MIN)
    expect(w.renewals(), 'the renewal goes again').toBeGreaterThan(renewals)
  },
)

test.each(['the routes', 'the renewal'])(
  '134 LT134.16, LT134.17.f: 403 session-not-administrator to %s: the sign-in page with the removed text, the tree gone',
  async (which) => {
    let out = false
    await shown({
      gatewayRoutes: () =>
        out && which === 'the routes' ? revoked() : reply(200, BODY),
      renewal: () =>
        out && which === 'the renewal' ? revoked() : reply(200, { lines: [] }),
    })
    out = true
    await tick(5 * MIN)
    expect(
      screen.getByRole('heading', { level: 1, name: en('signin-title') }),
    ).not.toBeNull()
    expect(document.body.textContent).toContain(en('session-revoked'))
    expect(tree()).toBeNull()
  },
)

// ── LT134.17: the session is kept (LT7) ─────────────────────────────────

test('134 LT134.17.a: with Live updates On one renewal at arrival, GET /api/logs/gateway, and one every 5 minutes; its lines are never shown', async () => {
  const w = await shown({
    renewal: () =>
      reply(200, {
        lines: [{ time: null, text: 'a line nobody sees' }],
      }),
  })
  expect(w.seen.filter((p) => p.startsWith('/api/logs/'))).toEqual([
    '/api/logs/gateway',
  ])
  await tick(5 * MIN - 1000)
  expect(w.renewals()).toBe(1)
  await tick(1000)
  expect(w.renewals()).toBe(2)
  await tick(5 * MIN)
  expect(w.renewals()).toBe(3)
  expect(document.body.textContent).not.toContain('a line nobody sees')
})

test('134 LT134.17.a: one at a time: a renewal not answered is not doubled', async () => {
  const w = await shown({
    renewal: () => new Promise<Response>(() => undefined),
  })
  expect(w.renewals()).toBe(1)
  const sw = liveSwitch()
  await fire(() => fireEvent.click(sw))
  await fire(() => fireEvent.click(sw))
  expect(w.renewals()).toBe(1)
})

test('134 LT134.17.a, .d: Off: no renewal any more; On again: one at once, then every 5 minutes', async () => {
  const w = await shown()
  await fire(() => fireEvent.click(liveSwitch()))
  await tick(31 * MIN)
  expect(w.renewals()).toBe(1)
  await fire(() => fireEvent.click(liveSwitch()))
  expect(w.renewals()).toBe(2)
  await tick(5 * MIN)
  expect(w.renewals()).toBe(3)
})

test('134 LT134.17.b, LT134.14: hidden for 31 minutes: 6 renewals, no routes and no stream; seen again, one read and one stream at once', async () => {
  const w = await busy()
  await act(async () => showTab('hidden'))
  await flush()
  const [routes, traffic] = [w.routes(), w.traffic()]
  const asked = w.seen.length
  await tick(31 * MIN)
  expect(w.seen.slice(asked)).toEqual(Array(6).fill('/api/logs/gateway'))
  await act(async () => showTab('visible'))
  await flush()
  await flush()
  expect(w.routes()).toBe(routes + 1)
  expect(w.traffic()).toBe(traffic + 1)
})

test.each<[string, Wire]>([
  ['serves nothing', { gatewayRoutes: () => reply(200, NO_MODEL) }],
  [
    'is off',
    {
      gatewayRoutes: unreachable,
      gatewayEnabled: () => reply(200, unit('inactive')),
    },
  ],
  [
    'is starting',
    {
      gatewayRoutes: unreachable,
      gatewayEnabled: () => reply(200, unit('activating')),
    },
  ],
  [
    'does not answer',
    {
      gatewayRoutes: unreachable,
      gatewayEnabled: () => reply(200, unit('active')),
    },
  ],
  [
    'gives no numbers',
    { gatewayTraffic: () => refused(429, 'gateway-traffic-full') },
  ],
])(
  '134 LT134.17.c: the window renews while the gateway %s',
  async (_, options) => {
    const w = await arrive(options)
    expect(w.renewals()).toBe(1)
    await tick(10 * MIN)
    expect(w.renewals()).toBe(3)
  },
)

test.each<[string, () => Response | Promise<Response>]>([
  ['503', () => refused(503, 'client-unavailable')],
  ['no network', () => Promise.reject(new TypeError('offline'))],
  ['another answer', () => refused(500, 'other')],
])(
  '134 LT134.17.e: a renewal answered %s shows nothing, and the next turn asks again',
  async (_, answer) => {
    const w = await busy({ renewal: answer })
    expect(w.renewals()).toBe(1)
    expect(text(note())).toBe('')
    expect(within(main()).queryByRole('alert')).toBeNull()
    await tick(5 * MIN)
    expect(w.renewals()).toBe(2)
    expect(tree()).not.toBeNull()
    // The silent stream has its own note by now (LT132.16): a fresh frame
    // takes it away, and nothing of the renewal is left in the strip.
    w.streams.at(-1)!.send(trafficEvent(BUSY))
    await flush()
    await tick(250)
    expect(text(note())).toBe('')
    expect(within(main()).queryByRole('alert')).toBeNull()
  },
)

// ── LT134.8, .9, .10: the design review's pins ──────────────────────────

test('134 LT134.8: with nothing to say the note is empty and the strip has no icon', async () => {
  await busy()
  expect(note().childNodes).toHaveLength(0)
  expect(document.querySelector('div.logs-strip svg')).toBeNull()
})

/** The last value the sheet's rules that match the element give a property,
 * comments and media blocks' heads aside. */
function sheet(el: Element, property: string): string | undefined {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replace(/@media[^{]*\{/g, '')
  let value: string | undefined
  for (const [, head, body] of css.matchAll(/([^{}]+)\{([^{}]*)\}/g)) {
    const matches = head!.split(',').some((selector) => {
      try {
        return el.matches(selector.trim())
      } catch {
        return false
      }
    })
    if (!matches) continue
    for (const declaration of body!.split(';')) {
      const [name, ...rest] = declaration.split(':')
      if (name!.trim() === property) value = rest.join(':').trim()
    }
  }
  return value
}

test('134 LT134.10: a link that opens a new tab keeps --space-1 between its words and its icon', async () => {
  await shown()
  const link = document.querySelector('.gateway-leaf-who a')!
  expect(link.querySelector('svg')).not.toBeNull()
  expect(sheet(link, 'gap')).toBe('var(--space-1)')
})

test('134 LT134.9: the on-request hint is as small as the other note under the tree', async () => {
  await shown()
  const hint = document.querySelector('#gateway-routes-on-request-hint')!
  expect(sheet(hint.previousElementSibling!, 'font-size')).toBe('var(--fs-sm)')
  expect(sheet(hint, 'font-size')).toBe('var(--fs-sm)')
})

// ── LT134.20: strings ───────────────────────────────────────────────────

test('134 LT134.20: en_US.json holds the brief’s words, and the intro is gone', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  for (const key of [
    'gateway-show-traffic',
    'gateway-routes-title',
    'gateway-traffic-opens-tab',
    'gateway-traffic-not-installed',
    'gateway-traffic-session-ended',
    'settings-session-intro',
  ])
    expect(file[key], key).toBe(en(key))
  expect(Object.keys(file)).not.toContain('gateway-routes-intro')
})
