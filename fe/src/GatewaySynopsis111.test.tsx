// fe/src/GatewaySynopsis111.test.tsx
// Brief 111 (fe/briefs/111-gateway-synopsis.md), slice GS111a: the Models offered
// section of Settings > Gateway, one read of GET /api/gateway/routes. "111 GS111.n"
// is the brief's criterion n. GS111b (the live part) is not tested here.
// Brief 132 (LT4a) replaces GS111.4 to .8 and .11 with the tree: see
// GatewayTree132.test.tsx.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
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

const HASH = '#/settings/gateway'
const ROUTES = '/api/gateway/routes'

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
  await within(main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return { bff, main }
}

/** The page with the route answering `body`, once the first path is drawn. */
async function loaded(body: unknown = TWO, options: BffOptions = {}) {
  const r = await open({ gatewayRoutes: () => reply(200, body), ...options })
  // An h3 of the section: the page's other cards have their own.
  await waitFor(() =>
    expect(r.main.querySelector('section#gateway-routes h3')).not.toBeNull(),
  )
  return r
}

const sectionOf = (main: HTMLElement): HTMLElement =>
  main.querySelector<HTMLElement>('section#gateway-routes')!
const text = (el: Element | null | undefined) =>
  el?.textContent?.replace(/\s+/g, ' ').trim() ?? ''
const message = (main: HTMLElement) =>
  main.querySelector<HTMLElement>('p#gateway-routes-message')
const reads = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', ROUTES).length

// ── GS111.1: place and heading ──────────────────────────────────────────

test('111 GS111.1: section#gateway-routes, labelled by its h2, sits after dl.assets and before Address and limits, then the p.intro', async () => {
  const { main } = await loaded()
  const section = sectionOf(main)
  expect(section, 'section#gateway-routes').not.toBeNull()
  expect(section.getAttribute('aria-labelledby')).toBe('gateway-routes-title')
  const h2 = section.querySelector('h2')!
  expect(h2.id).toBe('gateway-routes-title')
  expect(h2.textContent).toBe(en('gateway-routes-title'))
  const intro = h2.nextElementSibling!
  expect(intro.tagName).toBe('P')
  expect(intro.classList.contains('intro')).toBe(true)
  expect(text(intro)).toBe(en('gateway-routes-intro'))
  const dl = main.querySelector('dl.assets')!
  const limits = within(main).getByRole('heading', {
    level: 2,
    name: en('settings-gateway-settings-title'),
  })
  const after = (a: Node, b: Node) =>
    Boolean(a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING)
  expect(after(dl, section), 'after the Value list').toBe(true)
  expect(after(section, limits), 'before Address and limits').toBe(true)
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.textContent?.trim()),
  ).toEqual([
    en('gateway-routes-title'),
    en('settings-gateway-settings-title'),
    en('gateway-keys-title'),
  ])
})

test('111 GS111.1: heading order h1, h2, h3: the path is an h3 inside the section', async () => {
  const { main } = await loaded()
  const levels = Array.from(main.querySelectorAll('h1, h2, h3')).map(
    (h) => h.tagName,
  )
  expect(levels.slice(0, 3)).toEqual(['H1', 'H2', 'H3'])
  expect(sectionOf(main).querySelectorAll('h3')).toHaveLength(ENDPOINTS.length)
})

test('111 GS111.1: with the gateway not installed there is no section (the not-installed view is unchanged)', async () => {
  // As the manager answers it (124 GS124.7a): no `gateway` row.
  const rows = { ...SETTINGS.settings }
  delete rows.gateway
  const bff = fakeBff({
    settings: {
      ...SETTINGS,
      settings: rows,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByText(en('settings-gateway-not-installed'))
  await quiet(bff)
  expect(main.querySelector('#gateway-routes')).toBeNull()
  expect(reads(bff), 'no read').toBe(0)
})

// ── GS111.2: when the route is read ─────────────────────────────────────

test.each(['inactive', 'deactivating', 'failed', 'weird'])(
  '111 GS111.2: unit state %s: one Message gateway-routes-off in place of everything after the intro, and no read sent',
  async (state) => {
    const { bff, main } = await open({
      settings: unit(false, state),
      gatewayRoutes: () => reply(200, TWO),
    })
    await waitFor(() => expect(message(main)).not.toBeNull())
    await quiet(bff)
    const section = sectionOf(main)
    expect(text(message(main))).toBe(en('gateway-routes-off'))
    expect(message(main)!.tagName).toBe('P')
    expect(section.querySelector('h3'), 'no path').toBeNull()
    expect(section.querySelector('ul'), 'no list').toBeNull()
    expect(reads(bff), 'no read').toBe(0)
  },
)

test('111 GS111.2: unit state activating: gateway-routes-starting, and no read sent', async () => {
  const { bff, main } = await open({
    settings: unit(true, 'activating'),
    gatewayRoutes: () => reply(200, TWO),
  })
  await waitFor(() =>
    expect(text(message(main))).toBe(en('gateway-routes-starting')),
  )
  await quiet(bff)
  expect(reads(bff), 'no read').toBe(0)
  expect(sectionOf(main).querySelector('h3')).toBeNull()
})

test('111 GS111.2: when the unit becomes active (the 5 s poll), one read at once and the list replaces the sentence', async () => {
  let polls = 0
  const bff = fakeBff({
    settings: unit(true, 'activating'),
    gatewayRoutes: () => reply(200, TWO),
    gatewayEnabled: () => {
      polls += 1
      return reply(200, {
        installed: true,
        enabled: true,
        state: polls === 1 ? 'activating' : 'active',
      })
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // 62 GE.1: the nav's read of the unit came first and is not a poll.
  await quiet(bff)
  vi.useFakeTimers({
    toFake: ['setTimeout', 'clearTimeout', 'setInterval', 'clearInterval'],
  })
  navigate(HASH)
  const settle = async (ms: number) => {
    for (let left = ms; left > 0; left -= 500) {
      await act(async () => {
        await vi.advanceTimersByTimeAsync(Math.min(500, left))
      })
      await act(async () => {
        await new Promise((resolve) => setImmediate(resolve))
      })
    }
  }
  await settle(1000)
  const main = screen.getByRole('main')
  expect(text(message(main))).toBe(en('gateway-routes-starting'))
  expect(reads(bff)).toBe(0)
  await settle(5000)
  expect(text(message(main))).toBe(en('gateway-routes-starting'))
  await settle(5000)
  expect(reads(bff), 'one read once it is active').toBe(1)
  expect(main.querySelector('h3')?.textContent).toBe('/chat/completions')
  expect(message(main)).toBeNull()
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
  // The Switch, the URL and the sections below render as today.
  expect(main.querySelector('dl.assets')).not.toBeNull()
  expect(
    within(main).getByRole('heading', {
      level: 2,
      name: en('settings-gateway-settings-title'),
    }),
  ).toBeTruthy()
  h.resolve(reply(200, TWO))
  await within(main).findAllByRole('heading', { level: 3 })
  expect(within(section).queryByText(en('gateway-routes-loading'))).toBeNull()
  expect(section.querySelector('.skeleton, .skeleton-box')).toBeNull()
})

// ── GS111.9: empty ──────────────────────────────────────────────────────

test('111 GS111.9, 124 GS124.4: an answer with no path shows the same Message and link, and no h3', async () => {
  const { bff, main } = await open({
    gatewayRoutes: () => reply(200, routes()),
  })
  await waitFor(() => expect(message(main)).not.toBeNull())
  await quiet(bff)
  const section = sectionOf(main)
  expect(text(message(main))).toContain(en('gateway-routes-empty'))
  expect(section.querySelector('h3')).toBeNull()
  expect(
    within(section)
      .getByRole('link', { name: en('gateway-routes-empty-link') })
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
  expect(section.querySelector('h3')).toBeNull()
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
  const { main } = await open({
    gatewayRoutes: () => reply(401, { key: 'session-required', args: [] }),
  })
  expect(main).toBeTruthy()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
})

test('111 GS111.10: 403 session-not-administrator ends the session with the revoked text', async () => {
  await open({
    gatewayRoutes: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(document.body.textContent).toContain(en('session-revoked'))
})

test('111 GS111.10: 422 gateway-not-installed shows the page not-installed view', async () => {
  const { main } = await open({
    gatewayRoutes: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  await within(main).findByText(en('settings-gateway-not-installed'))
  expect(main.querySelector('#gateway-routes')).toBeNull()
})

// ── Strings ─────────────────────────────────────────────────────────────

test('111 GS111 strings: the 11 keys left are in en_US.json with the brief words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  const want: Record<string, string> = {
    'gateway-routes-title': 'Live traffic',
    'gateway-routes-intro':
      'Who answers each path, and what each one is serving now.',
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
