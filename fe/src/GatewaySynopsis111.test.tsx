// fe/src/GatewaySynopsis111.test.tsx
// Brief 111 (fe/briefs/111-gateway-synopsis.md), slice GS111a: the Models offered
// section of Settings > Gateway, one read of GET /api/gateway/routes. "111 GS111.n"
// is the brief's criterion n. GS111b (the live part) is not tested here.
// Brief 132 (LT4a) replaces GS111.4 to .8 and .11 with the tree: see
// GatewayTree132.test.tsx.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  render,
  screen,
  waitFor,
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

const HASH = '#/traffic'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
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
  endpoints: string[]
}
type Model = { name: string; available: boolean; instances: Inst[] }
type Path = { path: string; endpoints: string[]; models: Model[] }

const ENDPOINTS = [
  '/v1/chat/completions',
  '/v1/completions',
  '/v1/responses',
  '/v1/embeddings',
  '/v1/rerank',
  '/v1/models',
]

const inst = (over: Partial<Inst> = {}): Inst => ({
  id: '0f902a3d',
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  endpoints: ENDPOINTS,
  ...over,
})
const model = (
  name: string,
  instances: Inst[] = [inst()],
  available = true,
): Model => ({ name, available, instances })
const path = (models: Model[], p = '/v1'): Path => ({
  path: p,
  endpoints: ENDPOINTS,
  models,
})
const routes = (...paths: Path[]) => ({ paths })

const EMBED = 'Qwen3-Embedding-0.6B-Q8_0'
const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const embedder = (over: Partial<Inst> = {}) =>
  inst({
    id: '39740683',
    engine: 'llama.cpp',
    port: 23621,
    ...over,
  })
const TWO = routes(path([model(SWIFT), model(EMBED, [embedder()])]))

const unit = (enabled: boolean, state: string): SettingsBody => ({
  ...SETTINGS,
  gateway: { installed: true, enabled, state },
})
const ON = unit(true, 'active')

/** The page, on the gateway's unit `settings` (active by default). */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: ON, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('switch', { name: en('node-usage-live') })
  return { bff, main }
}

/** The page with the route answering `body`, once the first path is drawn. */
async function loaded(body: unknown = TWO, options: BffOptions = {}) {
  const r = await open({ gatewayRoutes: () => reply(200, body), ...options })
  await waitFor(() =>
    expect(r.main.querySelector('div.gateway-path h2')).not.toBeNull(),
  )
  return r
}

const sectionOf = (main: HTMLElement): HTMLElement => main
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const message = (main: HTMLElement) =>
  main.querySelector<HTMLElement>('p#gateway-routes-message')

// ── GS111.1: heading ────────────────────────────────────────────────────
// Its place in Settings > Gateway left with brief 134 (LT134.4).

test('111 GS111.1 (as 134 LT134.7, .10): heading order h1, h2: the window’s title, then each path', async () => {
  const { main } = await loaded()
  const levels = Array.from(main.querySelectorAll('h1, h2, h3')).map(
    (h) => h.tagName,
  )
  // 136 LT136.1: Speeds comes before the paths.
  expect(levels).toEqual(['H1', 'H2', ...ENDPOINTS.map(() => 'H2')])
  expect(main.querySelector('h2')!.textContent).toBe(en('speeds-title'))
})

// ── GS111.2: when the route is read ─────────────────────────────────────

/** The window over a gateway that does not serve: its poll answers 503 and the
 * unit's state says why (134 LT134.11). */
const notServing = (state: string): BffOptions => ({
  gatewayRoutes: () => reply(503, { key: 'gateway-unreachable', args: [] }),
  gatewayEnabled: () =>
    reply(200, { installed: true, enabled: state !== 'inactive', state }),
})

test.each(['inactive', 'deactivating', 'failed', 'weird'])(
  '111 GS111.2 (as 134 LT134.11): unit state %s: one Message gateway-routes-off and no tree',
  async (state) => {
    const { main } = await open(notServing(state))
    await waitFor(() => expect(message(main)).not.toBeNull())
    // The link to the gateway's settings follows the sentence.
    expect(text(message(main))).toBe(
      `${en('gateway-routes-off')} ${en('gateway-traffic-open-settings')} ${en('gateway-traffic-opens-tab')}`,
    )
    expect(message(main)!.tagName).toBe('P')
    expect(main.querySelector('h2'), 'no path').toBeNull()
    expect(main.querySelector('ul'), 'no list').toBeNull()
  },
)

test('111 GS111.2 (as 134 LT134.11): unit state activating: gateway-routes-starting, and no tree', async () => {
  const { main } = await open(notServing('activating'))
  await waitFor(() =>
    expect(text(message(main))).toBe(en('gateway-routes-starting')),
  )
  expect(main.querySelector('h2')).toBeNull()
})

// ── GS111.3: loading ────────────────────────────────────────────────────

test('111 GS111.3: while the first read is pending: a visually hidden status paragraph at once, the skeleton only after 300 ms, and the rest of the page does not wait', async () => {
  const h = held()
  const { main } = await open({ gatewayRoutes: () => h.answer() })
  const section = sectionOf(main)
  const loading = within(section).getByText(en('gateway-routes-loading'))
  expect(loading.tagName).toBe('P')
  expect(loading.getAttribute('role')).toBe('status')
  expect(loading.classList.contains('visually-hidden')).toBe(true)
  expect(
    section.querySelector('.skeleton, .skeleton-box'),
    'not yet',
  ).toBeNull()
  await waitFor(() =>
    expect(
      section.querySelectorAll('.skeleton, .skeleton-box').length,
    ).toBeGreaterThan(0),
  )
  // The two switches are there from the first paint (134 LT134.7).
  expect(within(main).getAllByRole('switch')).toHaveLength(2)
  h.resolve(reply(200, TWO))
  await within(main).findAllByRole('heading', { level: 2 })
  expect(within(section).queryByText(en('gateway-routes-loading'))).toBeNull()
  expect(section.querySelector('.skeleton, .skeleton-box')).toBeNull()
})

// ── GS111.9: empty ──────────────────────────────────────────────────────

test('111 GS111.9, 124 GS124.4: an answer with no path shows the same Message and link, and no h2', async () => {
  const { bff, main } = await open({
    gatewayRoutes: () => reply(200, routes()),
  })
  await waitFor(() => expect(message(main)).not.toBeNull())
  await quiet(bff)
  const section = sectionOf(main)
  expect(text(message(main))).toContain(en('gateway-routes-empty'))
  expect(section.querySelector('h2')).toBeNull()
  expect(
    within(section)
      .getByRole('link', {
        name: new RegExp(`^${en('gateway-routes-empty-link')}`),
      })
      .getAttribute('href'),
  ).toBe('#/profiles/instance')
})

// ── GS111.10: errors of the first read ──────────────────────────────────

test('111 GS111.10: 503 gateway-unreachable: one Message with api-gateway-unreachable, not an alert, no Read again button', async () => {
  const { bff, main } = await open({
    gatewayRoutes: () => reply(503, { key: 'gateway-unreachable', args: [] }),
  })
  await waitFor(() => expect(message(main)).not.toBeNull())
  await quiet(bff)
  expect(text(message(main))).toBe(en('api-gateway-unreachable'))
  const section = sectionOf(main)
  expect(section.querySelector('[role="alert"]')).toBeNull()
  expect(within(section).queryByRole('button')).toBeNull()
  expect(section.querySelector('h2')).toBeNull()
})

test.each([
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
  ],
  ['502 client-other', () => reply(502, { key: 'client-other', args: [] })],
  ['a body of another shape', () => reply(200, { nothing: true })],
  ['a paths that is not a list', () => reply(200, { paths: 'x' })],
  ['a network error', () => Promise.reject(new TypeError('Failed to fetch'))],
])(
  '111 GS111.10: %s: gateway-routes-read-failed, no button',
  async (_n, answer) => {
    const { bff, main } = await open({ gatewayRoutes: answer })
    await waitFor(() => expect(message(main)).not.toBeNull())
    await quiet(bff)
    expect(text(message(main))).toBe(en('gateway-routes-read-failed'))
    expect(within(sectionOf(main)).queryByRole('button')).toBeNull()
    expect(sectionOf(main).querySelector('[role="alert"]')).toBeNull()
  },
)

test('111 GS111.10: 401 session-required ends the session on the sign-in page', async () => {
  fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(401, { key: 'session-required', args: [] }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
})

test('111 GS111.10: 403 session-not-administrator ends the session with the revoked text', async () => {
  fakeBff({
    settings: ON,
    gatewayRoutes: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(document.body.textContent).toContain(en('session-revoked'))
})

test('111 GS111.10: 422 gateway-not-installed shows not installed (134 LT134.13)', async () => {
  fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByText(en('gateway-traffic-not-installed'))
  expect(main.querySelector('.gateway-board')).toBeNull()
})

// ── Strings ─────────────────────────────────────────────────────────────

test('111 GS111 strings: the 10 keys left are in en_US.json with the brief words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  const want: Record<string, string> = {
    'gateway-routes-title': 'Gateway live traffic',
    'gateway-routes-loading': 'Loading the models the gateway offers…',
    'gateway-routes-checking': 'Not checked by the gateway yet.',
    'gateway-routes-not-answering': 'Not answering the gateway.',
    'gateway-routes-not-listed':
      'Does not offer this name yet: restart the instance to apply it.',
    'gateway-routes-empty':
      'No model is offered yet: no instance serves a configuration.',
    'gateway-routes-off': 'The gateway is not running, so it offers no model.',
    'gateway-routes-starting':
      'The gateway is starting: its models show once it answers.',
    'gateway-routes-read-failed':
      'Could not read the models the gateway offers. The page keeps trying.',
    'api-gateway-unreachable':
      'The gateway did not answer: it may be starting or stopped.',
  }
  const got = Object.fromEntries(Object.keys(want).map((k) => [k, file[k]]))
  expect(got).toEqual(want)
})
