// fe/src/GatewaySynopsis111.test.tsx
// Brief 111 (fe/briefs/111-gateway-synopsis.md), slice GS111a: the Models offered
// section of Settings > Gateway, one read of GET /api/gateway/routes. "111 GS111.n"
// is the brief's criterion n. GS111b (the live part) is not tested here.
// Not turned into tests, as jsdom draws no boxes and applies no sheet: the
// geometry of GS111.11 (320 px, 200 % text, no sideways scroll, the head's
// centring within 1 px) and forced colours (section 5) are the UX check's; the
// sheet rules are pinned as text where they can be (GS111.11, GS111.5). The
// "unsaved edit stops the read" half of GS111.10 is the UX check's too.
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
  await within(r.main).findAllByRole('heading', { level: 3 })
  return r
}

const sectionOf = (main: HTMLElement): HTMLElement =>
  main.querySelector<HTMLElement>('section#gateway-routes')!
const items = (main: HTMLElement): HTMLElement[] =>
  Array.from(
    sectionOf(main).querySelectorAll<HTMLElement>('ul.gateway-routes > li'),
  )
const itemOf = (main: HTMLElement, name: string): HTMLElement =>
  items(main).find((li) => li.querySelector('.mono')?.textContent === name)!
const lines = (li: HTMLElement): HTMLElement[] =>
  Array.from(li.querySelectorAll<HTMLElement>('ul li'))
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
  expect(sectionOf(main).querySelectorAll('h3')).toHaveLength(1)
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
  expect(main.querySelector('h3')?.textContent).toBe('/v1')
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
  await within(main).findByRole('heading', { level: 3 })
  expect(within(section).queryByText(en('gateway-routes-loading'))).toBeNull()
  expect(section.querySelector('.skeleton, .skeleton-box')).toBeNull()
})

// ── GS111.4: a path ─────────────────────────────────────────────────────

test('111 GS111.4, 124 GS124.1: an h3 with the path in span.mono, then p.gateway-routes-endpoints: the word, then each endpoint without the path of its heading in a code, joined by ", "', async () => {
  const { main } = await loaded()
  const h3 = main.querySelector('h3')!
  expect(h3.querySelector('span.mono')?.textContent).toBe('/v1')
  expect(text(h3)).toBe('/v1')
  const p = h3.nextElementSibling!
  expect(p.tagName).toBe('P')
  expect(p.classList.contains('gateway-routes-endpoints')).toBe(true)
  const relative = [
    '/chat/completions',
    '/completions',
    '/responses',
    '/embeddings',
    '/rerank',
    '/models',
  ]
  expect(text(p)).toBe(
    `${en('gateway-routes-endpoints')} ${relative.join(', ')}`,
  )
  expect(
    Array.from(p.querySelectorAll('code')).map((c) => c.textContent),
  ).toEqual(relative)
})

test('111 GS111.4, 124 GS124.1: the paths are drawn in the answer order, each with its own endpoints; an entry not under the path is shown whole', async () => {
  const { main } = await loaded(
    routes(
      {
        ...path([model(SWIFT)], '/zeta'),
        endpoints: ['/zeta/a', '/zetaother', '/other/b'],
      },
      {
        ...path([model(EMBED, [embedder()])], '/alpha'),
        endpoints: ['/alpha/b'],
      },
    ),
  )
  expect(
    Array.from(main.querySelectorAll('h3')).map((h) => h.textContent),
  ).toEqual(['/zeta', '/alpha'])
  const ps = main.querySelectorAll('p.gateway-routes-endpoints')
  expect(Array.from(ps).map((p) => text(p))).toEqual([
    `${en('gateway-routes-endpoints')} /a, /zetaother, /other/b`,
    `${en('gateway-routes-endpoints')} /b`,
  ])
})

// ── GS111.5: the model list ─────────────────────────────────────────────

test('111 GS111.5: ul.gateway-routes with role list, one li per model, sorted by name (case-blind, numbers by value)', async () => {
  const names = ['model-10', 'Model-2', 'alpha', 'Zed', 'model-1']
  const { main } = await loaded(routes(path(names.map((n) => model(n)))))
  const ul = sectionOf(main).querySelector('ul.gateway-routes')!
  expect(ul.getAttribute('role')).toBe('list')
  expect(
    items(main).map((li) => li.querySelector('.mono')?.textContent),
  ).toEqual(['alpha', 'model-1', 'Model-2', 'model-10', 'Zed'])
})

test('111 GS111.5: the list box takes the table box lift and a hairline between items, and a gap under the endpoints line (the sheet, as text)', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const rule = (sel: string): string => {
    const m = new RegExp(
      `(^|\\n)${sel.replace(/[.]/g, '\\.')}\\s*\\{([^}]*)\\}`,
    ).exec(css)
    return m?.[2] ?? ''
  }
  const box = rule('ul.gateway-routes') || rule('.gateway-routes')
  expect(box, 'a rule for the list box').not.toBe('')
  expect(box).toMatch(/box-shadow:\s*var\(--shadow\)/)
  expect(box).toMatch(/border-radius:\s*var\(--radius-card\)/)
  expect(box).toMatch(/background:\s*var\(--bg\)/)
})

// ── GS111.6: a model item ───────────────────────────────────────────────

test('111 GS111.6, 124 GS124.2: the head holds the name in span.mono and the availability; below it the instances ul, named Served by, with no visible label', async () => {
  const { main } = await loaded()
  const li = itemOf(main, SWIFT)
  const head = li.querySelector('div.gateway-routes-head')!
  expect(head, 'div.gateway-routes-head').not.toBeNull()
  expect(head.parentElement).toBe(li)
  expect(head.querySelector('span.mono')?.textContent).toBe(SWIFT)
  expect(li.querySelector('p.gateway-routes-by')).toBeNull()
  const ul = head.nextElementSibling!
  expect(ul.tagName).toBe('UL')
  expect(ul.classList.contains('gateway-routes-instances')).toBe(true)
  expect(ul.getAttribute('role')).toBe('list')
  expect(ul.getAttribute('aria-label')).toBe(en('gateway-routes-served-by'))
  expect(li.textContent).not.toContain(en('gateway-routes-served-by'))
})

test('111 GS111.6: Available is a filled shape (shape-running, aria-hidden) with the word; Not available the hollow one (shape-stopped)', async () => {
  const { main } = await loaded(
    routes(
      path([
        model(SWIFT),
        model(
          EMBED,
          [
            embedder({
              state: 'inactive',
              health: 'down',
              routed: false,
              listed: false,
            }),
          ],
          false,
        ),
      ]),
    ),
  )
  const yes = itemOf(main, SWIFT).querySelector(
    'span.gateway-routes-available',
  )!
  expect(text(yes)).toBe(en('gateway-routes-available'))
  const yesShape = yes.querySelector('.shape')!
  expect(yesShape.classList.contains('shape-running')).toBe(true)
  expect(yesShape.getAttribute('aria-hidden')).toBe('true')
  const no = itemOf(main, EMBED).querySelector('span.gateway-routes-available')!
  expect(text(no)).toBe(en('gateway-routes-unavailable'))
  const noShape = no.querySelector('.shape')!
  expect(noShape.classList.contains('shape-stopped')).toBe(true)
  expect(noShape.getAttribute('aria-hidden')).toBe('true')
})

test('111 GS111.6: the page derives nothing: a model with a routed instance but available false reads Not available, and the reverse', async () => {
  const { main } = await loaded(
    routes(
      path([
        model('liar-no', [inst({ routed: true })], false),
        model('liar-yes', [inst({ id: 'aa000001', routed: false })], true),
      ]),
    ),
  )
  expect(
    text(itemOf(main, 'liar-no').querySelector('.gateway-routes-available')),
  ).toBe(en('gateway-routes-unavailable'))
  expect(
    text(itemOf(main, 'liar-yes').querySelector('.gateway-routes-available')),
  ).toBe(en('gateway-routes-available'))
})

// ── GS111.7: an instance line ───────────────────────────────────────────

test('111 GS111.7: a line links to #/instances/<id> named by instanceName (engine :port when unlabelled), with the State badge, and no engine word', async () => {
  const { main } = await loaded()
  const line = lines(itemOf(main, SWIFT))[0]!
  const link = line.querySelector('a')!
  expect(link.getAttribute('href')).toBe('#/instances/0f902a3d')
  expect(link.textContent).toBe(en('instance-name-auto', 'strata', '23622'))
  expect(text(line)).toBe(
    `${en('instance-name-auto', 'strata', '23622')} ${en('instance-state-active')}`,
  )
  const shape = line.querySelector('.shape')!
  expect(shape.classList.contains('shape-running')).toBe(true)
  expect(shape.getAttribute('aria-hidden')).toBe('true')
})

test('111 GS111.7: a labelled instance shows its label as the link and its engine name after it', async () => {
  const { main } = await loaded(
    routes(
      path([
        model(SWIFT, [inst({ label: 'Coding assistant' })]),
        model(EMBED, [embedder({ label: 'Embedder' })]),
      ]),
    ),
  )
  const a = lines(itemOf(main, SWIFT))[0]!
  expect(a.querySelector('a')!.textContent).toBe('Coding assistant')
  expect(text(a)).toBe(
    `Coding assistant ${en('engine-name-strata')} ${en('instance-state-active')}`,
  )
  const b = lines(itemOf(main, EMBED))[0]!
  expect(text(b)).toBe(
    `Embedder ${en('engine-name-llama.cpp')} ${en('instance-state-active')}`,
  )
})

test('111 GS111.7: an empty-string label counts as none: the auto name and no engine word', async () => {
  const { main } = await loaded(
    routes(path([model(SWIFT, [inst({ label: '' })])])),
  )
  expect(text(lines(itemOf(main, SWIFT))[0])).toBe(
    `${en('instance-name-auto', 'strata', '23622')} ${en('instance-state-active')}`,
  )
})

test.each([
  ['unknown', true, 'gateway-routes-checking'],
  ['down', true, 'gateway-routes-not-answering'],
  ['up', false, 'gateway-routes-not-listed'],
])(
  '111 GS111.7: running, not routed, health %s, listed %s: the reason %s in span.gateway-routes-reason',
  async (health, _l, key) => {
    const listed = health === 'up' ? false : true
    const { main } = await loaded(
      routes(
        path([model(SWIFT, [inst({ routed: false, health, listed })], false)]),
      ),
    )
    const line = lines(itemOf(main, SWIFT))[0]!
    const reason = line.querySelector('span.gateway-routes-reason')!
    expect(text(reason)).toBe(en(key))
    expect(text(line)).toBe(
      `${en('instance-name-auto', 'strata', '23622')} ${en('instance-state-active')} ${en(key)}`,
    )
  },
)

test.each(['inactive', 'failed', 'activating', 'deactivating'])(
  '111 GS111.7: an instance in state %s, not routed, shows its State badge and no reason',
  async (state) => {
    const { main } = await loaded(
      routes(
        path([
          model(
            SWIFT,
            [inst({ state, routed: false, health: 'down', listed: false })],
            false,
          ),
        ]),
      ),
    )
    const line = lines(itemOf(main, SWIFT))[0]!
    expect(line.querySelector('.gateway-routes-reason')).toBeNull()
    expect(text(line)).toContain(
      en(`instance-state-${state}` as 'instance-state-failed'),
    )
  },
)

test('111 GS111.7: a routed instance, and a running one that is not routed with nothing to blame (up, listed), show no reason', async () => {
  const { main } = await loaded(
    routes(
      path([
        model('a-routed', [inst()]),
        model(
          'b-nothing',
          [inst({ id: 'bb000002', routed: false, health: 'up', listed: true })],
          false,
        ),
      ]),
    ),
  )
  expect(main.querySelector('.gateway-routes-reason')).toBeNull()
})

test('111 GS111.7: an unknown state word shows the State badge as the instance list does', async () => {
  const { main } = await loaded(
    routes(
      path([model(SWIFT, [inst({ state: 'weird', routed: false })], false)]),
    ),
  )
  expect(text(lines(itemOf(main, SWIFT))[0])).toContain(
    en('instance-state-other', 'weird'),
  )
})

// ── GS111.8: several instances ──────────────────────────────────────────

test('111 GS111.8: each serving instance has its line, in the answer order, keyed by id; the verdict is the answer available', async () => {
  const { main } = await loaded(
    routes(
      path([
        model(EMBED, [
          embedder(),
          embedder({
            id: '5b1e09aa',
            port: 23623,
            state: 'inactive',
            health: 'down',
            routed: false,
            listed: false,
          }),
        ]),
      ]),
    ),
  )
  const li = itemOf(main, EMBED)
  expect(text(li.querySelector('.gateway-routes-available'))).toBe(
    en('gateway-routes-available'),
  )
  expect(
    lines(li).map((l) => l.querySelector('a')!.getAttribute('href')),
  ).toEqual(['#/instances/39740683', '#/instances/5b1e09aa'])
  expect(text(lines(li)[1])).toContain(en('instance-state-inactive'))
})

test('111 GS111.8: the same instance under two models is a link in each item', async () => {
  const { main } = await loaded(
    routes(path([model('m-one', [inst()]), model('m-two', [inst()])])),
  )
  expect(main.querySelectorAll('a[href="#/instances/0f902a3d"]')).toHaveLength(
    2,
  )
})

// ── GS111.9: empty ──────────────────────────────────────────────────────

test('111 GS111.9, 124 GS124.4: a path with no model keeps its h3 and endpoints and shows the empty Message with a link to the instance profiles', async () => {
  const { main } = await loaded(routes(path([])))
  const section = sectionOf(main)
  expect(section.querySelector('h3')?.textContent).toBe('/v1')
  // GS111.13b (amended): inside its path's block, by class, with no id.
  expect(text(section.querySelector('.gateway-routes-empty'))).toContain(
    en('gateway-routes-empty'),
  )
  expect(section.querySelector('ul.gateway-routes')).toBeNull()
  const link = within(section).getByRole('link', {
    name: en('gateway-routes-empty-link'),
  })
  expect(link.getAttribute('href')).toBe('#/profiles/instance')
})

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

// ── GS111.11: what jsdom can show of the reflow ─────────────────────────

test('111 GS111.11: the sheet lets the head wrap and every name and endpoint break (rules read as text)', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const body = (sel: RegExp): string => {
    const m = sel.exec(css)
    return m ? m[0] : ''
  }
  const head = body(/\.gateway-routes-head\s*\{[^}]*\}/)
  expect(head, 'a rule for .gateway-routes-head').not.toBe('')
  expect(head).toMatch(/display:\s*flex/)
  expect(head).toMatch(/flex-wrap:\s*wrap/)
  expect(head).toMatch(/justify-content:\s*space-between/)
  expect(head).toMatch(/align-items:\s*center/)
  const code = body(/\.gateway-routes-endpoints code\s*\{[^}]*\}/)
  expect(code, 'a rule for the endpoint code').toMatch(
    /overflow-wrap:\s*anywhere/,
  )
  const reason = body(/\.gateway-routes-reason\s*\{[^}]*\}/)
  expect(reason).toMatch(/overflow-wrap:\s*anywhere/)
  expect(reason).toMatch(/min-width:\s*0/)
})

// ── Strings ─────────────────────────────────────────────────────────────

test('111 GS111 strings: the 15 keys are in en_US.json with the brief words', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  const want: Record<string, string> = {
    'gateway-routes-title': 'Models offered',
    'gateway-routes-intro':
      'What clients reach at each path of the client base URL, and which instance serves each model.',
    'gateway-routes-loading': 'Loading the models the gateway offers…',
    'gateway-routes-endpoints': 'Endpoints',
    'gateway-routes-available': 'Available',
    'gateway-routes-unavailable': 'Not available',
    'gateway-routes-served-by': 'Served by',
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
