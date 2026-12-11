// fe/src/SettingsSystemGateway36b.test.tsx
// Brief 36 (fe/briefs/36-settings.md), slice NS3b: the Settings group's System
// page (#/settings/system, the models folder) and Gateway page
// (#/settings/gateway), read only, from the same GET /api/settings the Network
// page reads. "36 NS3b.n" is the brief's criterion n. The nav-order lists of
// the other suites and NS3.1's list, which NS3b.1 replaces, are amended in
// their own files; the UX check's states and the notice-spacing probe are the
// coder's (fe/ux), and NS3b.10's measured 12 px is the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  arrived,
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  settingsWith,
  flushEffects,
  settled,
  startAt,
  type BffOptions,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'

const SYSTEM = '#/settings/system'
const GATEWAY = '#/settings/gateway'
const GET = '/api/settings'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Page = {
  name: string
  hash: string
  link: string
  icon: string
  title: string
}

const PAGES: Page[] = [
  {
    name: 'System',
    hash: SYSTEM,
    link: 'nav-settings-system',
    icon: 'hard-drive',
    title: 'settings-system-title',
  },
  {
    name: 'Gateway',
    hash: GATEWAY,
    link: 'nav-settings-gateway',
    icon: 'waypoints',
    title: 'settings-gateway-title',
  },
]

const nav = (): HTMLElement =>
  screen.getByRole('navigation', { name: en('nav-label') })

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = SYSTEM) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  const rerender = () => view.rerender(<App />)
  return { bff, main: screen.getByRole('main'), rerender }
}

/** The page once its read landed: its value list is there. */
async function loaded(options: BffOptions = {}, hash = SYSTEM) {
  const r = await open(options, hash)
  await within(r.main).findByRole('heading', { level: 1 })
  await waitFor(() =>
    expect(
      r.main.querySelector('dl, fieldset') ??
        within(r.main).queryByText(en('settings-gateway-not-installed')),
      'the page loaded',
    ).not.toBeNull(),
  )
  return r
}

const loadedBody = (body: SettingsBody, hash = SYSTEM) =>
  loaded({ settings: () => reply(200, body) }, hash)

/** The elements that follow `el` as its siblings. */
function after(el: Element): Element[] {
  const out: Element[] = []
  for (let e = el.nextElementSibling; e !== null; e = e.nextElementSibling)
    out.push(e)
  return out
}

const h1Of = (main: HTMLElement): HTMLElement =>
  within(main).getByRole('heading', { level: 1 })

const rowsOf = (dl: Element): Array<[string, HTMLElement]> =>
  Array.from(dl.querySelectorAll('dt')).map((dt) => [
    dt.textContent?.trim() ?? '',
    dt.nextElementSibling as HTMLElement,
  ])

/** The dd of the row whose dt reads `term`. */
function ddOf(main: HTMLElement, term: string): HTMLElement {
  const dl = main.querySelector('dl.assets')
  if (!dl) throw new Error('no dl.assets')
  const row = rowsOf(dl).find(([t]) => t === term)
  if (!row) throw new Error(`no row ${term}`)
  return row[1]
}

/** The System page's read-only view (brief 65 NS6c.9): the bff's readOnly row,
 * the folder under the h1 as a dl row, then the by-hand sentence. */
const windowsRow = (row: Partial<SettingRow> = {}): SettingsBody =>
  settingsWith({ 'node.models-dir': { readOnly: true, ...row } })

const isMono = (el: Element): boolean =>
  el.classList.contains('mono') || el.querySelector('.mono') !== null

/** No element of the page outside the nav can take the focus. */
function nothingFocusable(main: HTMLElement) {
  expect(
    Array.from(
      main.querySelectorAll('a, button, input, select, textarea, [tabindex]'),
    )
      .filter((el) => el.closest('nav') === null)
      .filter((el) => el.tagName !== 'H1'),
    'nothing on the page is focusable',
  ).toEqual([])
}

/** `SETTINGS` without some settings and some top-level keys. */
function without(ids: string[], top: string[] = []): unknown {
  const settings: Record<string, unknown> = { ...SETTINGS.settings }
  for (const id of ids) delete settings[id]
  const body: Record<string, unknown> = { ...SETTINGS, settings }
  for (const key of top) delete body[key]
  return body
}

const TRIANGLE_ALERT_MARK = 'M12 9v4'

/** The Notice after `prev`: a p.notice with the triangle-alert icon, no role. */
function noticeAfter(prev: Element, text: string) {
  const notice = prev.nextElementSibling as HTMLElement | null
  expect(notice, 'something follows').not.toBeNull()
  expect(notice!.classList.contains('notice'), 'a .notice').toBe(true)
  expect(notice!.getAttribute('role'), 'no alert: nobody acted').toBeNull()
  expect(
    notice!.querySelector('[role]'),
    'nothing inside has a role',
  ).toBeNull()
  const icon = notice!.querySelector('svg.icon')
  expect(icon, 'its icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden')).toBe('true')
  expect(
    icon!.querySelector(`path[d="${TRIANGLE_ALERT_MARK}"]`),
    'the triangle-alert icon',
  ).not.toBeNull()
  expect(notice!.textContent?.trim()).toBe(text)
}

// ── NS3b.1: the nav ─────────────────────────────────────────────────────

test('36 NS3b.1: signed in, the Settings list holds three li in order: Network, then System (#/settings/system, hard-drive icon first) and Gateway (#/settings/gateway, waypoints icon first), each icon aria-hidden, accessible names Network, System, Gateway (amended by 62 GE.2)', async () => {
  await open({}, '#/')
  // 62 GE.2: the Gateway entry is in the list once the nav's read answers installed.
  await screen.findByRole('link', { name: en('nav-settings-gateway') })
  const list = nav().querySelector('ul[aria-labelledby="nav-settings"]')
  expect(list, 'the Settings list').not.toBeNull()
  expect(
    Array.from(list!.children).map((li) => li.tagName),
    'three li',
  ).toEqual(['LI', 'LI', 'LI'])
  const links = Array.from(list!.children).map((li) => li.querySelector('a'))
  expect(
    links.map((a) => a?.getAttribute('href')),
    'in this order',
  ).toEqual(['#/settings/network', SYSTEM, GATEWAY])
  for (const [i, page] of PAGES.entries()) {
    const link = links[i + 1]!
    const icon = link.firstElementChild
    expect(icon?.tagName.toLowerCase(), `${page.name}: the icon first`).toBe(
      'svg',
    )
    expect(icon?.classList.contains('icon'), `${page.name}: svg.icon`).toBe(
      true,
    )
    expect(icon?.getAttribute('aria-hidden'), `${page.name}: hidden`).toBe(
      'true',
    )
    expect(link.textContent?.trim(), `${page.name}: the words`).toBe(
      en(page.link),
    )
    expect(
      within(nav()).getByRole('link', { name: page.name }),
      `accessible name ${page.name}`,
    ).toBe(link)
  }
  expect(
    within(nav()).getByRole('link', { name: 'Network' }),
    'accessible name Network',
  ).toBe(links[0])
})

// ── NS3b.2: routes, current page, title, focus ──────────────────────────

test.each(PAGES)(
  '36 NS3b.2: $hash renders the $name page: the h1 reads its title, the title is page-title filled with it and the focus is on the h1',
  async (page) => {
    const { main } = await open({}, page.hash)
    const h1 = await within(main).findByRole('heading', {
      level: 1,
      name: en(page.title),
    })
    await arrived(h1, en('page-title', en(page.title)))
  },
)

test.each(['#/settings/system/', '#/settings/gateway/', '#/settings/gateways'])(
  '36 NS3b.2: %s is the not-found page and sends no request to /api/settings',
  async (hash) => {
    const { bff, main } = await open({}, hash)
    expect(await within(main).findByText(en('not-found'))).toBeTruthy()
    await quiet(bff)
    expect(bff.to('GET', GET), 'nothing asked').toHaveLength(0)
  },
)

test.each(PAGES)(
  '36 NS3b.2: at $hash its link has aria-current="page" and no other nav link has one',
  async (page) => {
    await open({}, page.hash)
    const link = () => within(nav()).getByRole('link', { name: en(page.link) })
    await waitFor(() =>
      expect(link().getAttribute('aria-current')).toBe('page'),
    )
    expect(
      Array.from(nav().querySelectorAll('a'))
        .filter((a) => a !== link() && a.hasAttribute('aria-current'))
        .map((a) => a.hash),
      'no other link carries aria-current',
    ).toEqual([])
  },
)

test.each(PAGES)(
  '36 NS3b.2: a click on the $name link closes the open menu (amended by 62 GE.2)',
  async (page) => {
    await open({}, '#/about')
    const button = screen.getByRole('button', { name: en('nav-menu') })
    fireEvent.click(button)
    expect(button.getAttribute('aria-expanded'), 'open').toBe('true')
    // 62 GE.2: the Gateway entry lands after the nav's read.
    const link = await within(nav()).findByRole('link', { name: en(page.link) })
    fireEvent.click(link)
    await waitFor(() =>
      expect(button.getAttribute('aria-expanded'), 'closed').toBe('false'),
    )
  },
)

// ── NS3b.3: read, loading, failure ──────────────────────────────────────

test.each(PAGES)(
  '36 NS3b.3 (amended by 61 GK.2, 62 GE.1): the $name page sends exactly one GET /api/settings per arrival and nothing else of its own (the Gateway page also its keys read; the nav gateway read is the session one); staying sends no more',
  async (page) => {
    const { bff } = await loaded({}, page.hash)
    await quiet(bff)
    expect(bff.to('GET', GET), 'one read').toHaveLength(1)
    expect(
      bff.calls
        .filter(
          (c) =>
            c.path.startsWith('/api/') &&
            !/^\/api\/(session|version|node|instances|profiles\/names)/.test(
              c.path,
            ),
        )
        .map((c) => `${c.method} ${c.path}`)
        .sort(),
      'the page sends nothing else but the nav read of the gateway',
    ).toEqual(
      // 62 GE.1: the order of the nav's read against the page's is not pinned.
      page.hash === GATEWAY
        ? [
            `GET ${GET}`,
            'GET /api/gateway/enabled',
            'GET /api/gateway/keys',
          ].sort()
        : [`GET ${GET}`, 'GET /api/gateway/enabled'].sort(),
    )
    navigate('#/about')
    await within(screen.getByRole('main')).findByRole('heading', {
      level: 1,
      name: en('about-title'),
    })
    navigate(page.hash)
    await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(2))
    await quiet(bff)
    expect(bff.to('GET', GET), 'one per arrival').toHaveLength(2)
  },
)

test.each(PAGES)(
  '36 NS3b.3: while the $name read is open, the h1 and the hidden status settings-loading at once, the three-line skeleton only after 300 ms, and no dl',
  async (page) => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const h = held()
    const { main } = await open({ settings: h.answer }, page.hash)
    expect(
      await within(main).findByRole('heading', {
        level: 1,
        name: en(page.title),
      }),
    ).toBeTruthy()
    const status = await within(main).findByRole('status')
    expect(status.textContent?.trim()).toBe(en('settings-loading'))
    expect(status.classList.contains('visually-hidden')).toBe(true)
    expect(main.querySelectorAll('.skeleton').length, 'no skeleton yet').toBe(0)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(300)
    })
    const lines = main.querySelectorAll('.skeleton')
    expect(lines.length, 'three lines').toBe(3)
    expect(lines[0]!.parentElement!.getAttribute('aria-hidden')).toBe('true')
    expect(main.querySelector('dl'), 'no dl yet').toBeNull()
    h.resolve(reply(200, SETTINGS))
    await waitFor(() =>
      expect(main.querySelector('dl, fieldset')).not.toBeNull(),
    )
  },
)

test.each(PAGES)(
  '36 NS3b.3: a 401 on the $name page shows the sign-in page in place',
  async (page) => {
    const { main } = await open(
      { settings: () => reply(401, { key: 'session-required', args: [] }) },
      page.hash,
    )
    await within(main).findByRole('heading', {
      level: 1,
      name: en('signin-title'),
    })
  },
)

test.each(PAGES)(
  '36 NS3b.3: a 503 client-unavailable on the $name page shows api-client-unavailable and a secondary Read again, no alert, no dl',
  async (page) => {
    const { main } = await open(
      { settings: () => reply(503, { key: 'client-unavailable', args: [] }) },
      page.hash,
    )
    const msg = await within(main).findByText(en('api-client-unavailable'))
    expect(msg.getAttribute('role')).toBeNull()
    expect(main.querySelector('[role="alert"]')).toBeNull()
    const button = within(main).getByRole('button', { name: en('read-again') })
    expect(button.classList.contains('secondary')).toBe(true)
    expect(main.querySelector('dl'), 'no list').toBeNull()
  },
)

const malformed = (over: Record<string, unknown>) => settingsWith(over as never)

const SYSTEM_BAD: Array<[string, unknown]> = [
  ['a body lacking node.models-dir', without(['node.models-dir'])],
  [
    'a models-dir value that is a number',
    malformed({ 'node.models-dir': { value: 5 } }),
  ],
  [
    'a models-dir effective that is an object',
    malformed({ 'node.models-dir': { effective: {} } }),
  ],
  [
    'a models-dir reason that is a string',
    malformed({ 'node.models-dir': { reason: 'refused' } }),
  ],
  [
    'a models-dir that is not an object',
    { ...SETTINGS, settings: { ...SETTINGS.settings, 'node.models-dir': 'x' } },
  ],
]

const GATEWAY_BAD: Array<[string, unknown]> = [
  ['a body lacking gateway.listen', without(['gateway.listen'])],
  [
    'a gateway.listen value that is a number',
    malformed({ 'gateway.listen': { value: 5 } }),
  ],
  [
    'a gateway.listen reason that is a string',
    malformed({ 'gateway.listen': { reason: 'refused' } }),
  ],
  ['a body lacking gateway', without([], ['gateway'])],
  [
    'a gateway whose installed is not a boolean',
    { ...SETTINGS, gateway: { ...SETTINGS.gateway, installed: 'yes' } },
  ],
  [
    'a gateway whose enabled is not a boolean',
    { ...SETTINGS, gateway: { ...SETTINGS.gateway, enabled: null } },
  ],
  [
    'a gateway whose state is not a string',
    { ...SETTINGS, gateway: { ...SETTINGS.gateway, state: 3 } },
  ],
  ['a body lacking gatewaySource', without([], ['gatewaySource'])],
  ['a gatewaySource that is not a string', { ...SETTINGS, gatewaySource: 1 }],
]

const FAILURES: Array<[string, string, BffOptions['settings']]> = [
  ...PAGES.flatMap((p): Array<[string, string, BffOptions['settings']]> => [
    [p.hash, 'a 500', () => reply(500, { key: 'client-other', args: [] })],
    [p.hash, 'a 200 that is not JSON', () => reply(200, 'oops')],
    [
      p.hash,
      'a network failure',
      () => Promise.reject(new TypeError('Failed to fetch')),
    ],
  ]),
  ...SYSTEM_BAD.map(
    ([name, body]): [string, string, BffOptions['settings']] => [
      SYSTEM,
      name,
      () => reply(200, body),
    ],
  ),
  ...GATEWAY_BAD.map(
    ([name, body]): [string, string, BffOptions['settings']] => [
      GATEWAY,
      name,
      () => reply(200, body),
    ],
  ),
]

test.each(FAILURES)(
  '36 NS3b.3: at %s, %s shows settings-failed (no alert) and Read again',
  async (hash, _name, settings) => {
    const { main } = await open({ settings }, hash)
    const msg = await within(main).findByText(en('settings-failed'))
    expect(msg.getAttribute('role')).toBeNull()
    expect(main.querySelector('[role="alert"]')).toBeNull()
    expect(
      within(main).getByRole('button', { name: en('read-again') }),
    ).toBeTruthy()
    expect(main.querySelector('dl'), 'no list').toBeNull()
  },
)

test.each(PAGES)(
  '36 NS3b.3: the $name read not answered within 15 s shows settings-failed and Read again',
  async (page) => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const h = held()
    const { main } = await open({ settings: h.answer }, page.hash)
    await within(main).findByRole('heading', { level: 1, name: en(page.title) })
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_000)
    })
    expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
    expect(
      within(main).getByRole('button', { name: en('read-again') }),
    ).toBeTruthy()
  },
)

test.each([
  [
    'the Network page with node.models-dir absent',
    '#/settings/network',
    without(['node.models-dir']),
  ],
  [
    'the System page with gateway, gatewaySource, gateway.listen and web.listen absent',
    SYSTEM,
    without(
      ['gateway.listen', 'web.listen', 'node.engine-ports'],
      ['gateway', 'gatewaySource'],
    ),
  ],
  [
    'the Gateway page with node.models-dir, web.listen and node.engine-ports absent',
    GATEWAY,
    without(['node.models-dir', 'web.listen', 'node.engine-ports']),
  ],
])(
  '36 NS3b.3: a page does not fail on a part it does not show: %s loads',
  async (_name, hash, body) => {
    const { bff, main } = await open({ settings: () => reply(200, body) }, hash)
    // The page's own sections: a list (System, Gateway) or a field (Network).
    await waitFor(() =>
      expect(main.querySelector('dl, fieldset')).not.toBeNull(),
    )
    await quiet(bff)
    expect(within(main).queryByText(en('settings-failed'))).toBeNull()
  },
)

test.each(PAGES)(
  '36 NS3b.3: on the $name page, Read again sends one new GET, a second click while open sends nothing, and on success the focus is on the h1',
  async (page) => {
    let n = 0
    const second = held()
    const { bff, main, rerender } = await open(
      {
        settings: (init) => {
          n += 1
          if (n === 1)
            return reply(503, { key: 'client-unavailable', args: [] })
          return second.answer(init)
        },
      },
      page.hash,
    )
    const button = await within(main).findByRole('button', {
      name: en('read-again'),
    })
    flushEffects(rerender)
    fireEvent.click(button)
    await within(main).findByText(en('settings-loading'))
    expect(bff.to('GET', GET), 'one new GET').toHaveLength(2)
    fireEvent.click(button)
    await quiet(bff)
    expect(bff.to('GET', GET), 'a second click sends nothing').toHaveLength(2)
    second.resolve(reply(200, SETTINGS))
    const h1 = h1Of(main)
    await waitFor(() =>
      expect(main.querySelector('dl, fieldset')).not.toBeNull(),
    )
    await settled(rerender, () =>
      expect(document.activeElement, 'the focus is on the h1').toBe(h1),
    )
  },
)

test.each(PAGES)(
  '36 NS3b.3: on the $name page, a new failure after Read again leaves the focus on the button',
  async (page) => {
    let n = 0
    const { bff, main, rerender } = await open(
      {
        settings: () => {
          n += 1
          return n === 1
            ? reply(503, { key: 'client-unavailable', args: [] })
            : reply(500, { key: 'client-other', args: [] })
        },
      },
      page.hash,
    )
    const button = await within(main).findByRole('button', {
      name: en('read-again'),
    })
    flushEffects(rerender)
    button.focus()
    fireEvent.click(button)
    await within(main).findByText(en('settings-failed'))
    await quiet(bff)
    expect(bff.to('GET', GET)).toHaveLength(2)
    const again = within(main).getByRole('button', { name: en('read-again') })
    await settled(rerender, () =>
      expect(document.activeElement, 'the focus stays on the button').toBe(
        again,
      ),
    )
  },
)

// ── NS3b.4: System loaded ───────────────────────────────────────────────

test('36 NS3b.4: under the h1 one h2 Models folder, a p.intro, a dl.assets with one row Folder; the default path in .mono with (default) in a span.muted after a space; nothing focusable', async () => {
  const { main } = await loadedBody(windowsRow())
  const h1 = h1Of(main)
  expect(h1.textContent?.trim()).toBe(en('settings-system-title'))
  const rest = after(h1)
  expect(
    rest.map((e) => e.tagName),
    'h2, p, dl, the by-hand p (65 NS6c.9)',
  ).toEqual(['H2', 'P', 'DL', 'P'])
  expect(rest[0]!.textContent?.trim()).toBe(en('settings-models-dir-title'))
  expect(rest[1]!.classList.contains('intro'), 'a p.intro').toBe(true)
  expect(rest[1]!.textContent?.trim()).toBe(en('settings-models-dir-intro'))
  expect(rest[2]!.classList.contains('assets'), 'dl.assets').toBe(true)
  const rows = rowsOf(rest[2]!)
  expect(
    rows.map(([t]) => t),
    'one row',
  ).toEqual([en('settings-folder')])
  const dd = rows[0]![1]
  expect(dd.tagName).toBe('DD')
  expect(dd.textContent, 'the path, a space, the mark').toBe(
    `/var/lib/private-ai/models ${en('settings-default')}`,
  )
  const mono = dd.querySelector('.mono')
  expect(mono?.textContent, 'the path in .mono').toBe(
    '/var/lib/private-ai/models',
  )
  const mark = dd.querySelector('span.muted')
  expect(mark?.textContent).toBe(en('settings-default'))
  expect(mark!.closest('.mono'), 'the mark in the body font').toBeNull()
  expect(main.querySelectorAll('h2').length, 'one h2').toBe(1)
  nothingFocusable(main)
})

test('36 NS3b.4: a file value shows the path in .mono with no (default)', async () => {
  const { main } = await loadedBody(
    windowsRow({ value: '/srv/models', effective: '/srv/models' }),
  )
  const dd = ddOf(main, en('settings-folder'))
  expect(dd.textContent?.trim()).toBe('/srv/models')
  expect(isMono(dd), '.mono').toBe(true)
  expect(dd.querySelector('.muted'), 'no (default)').toBeNull()
})

test('36 NS3b.4: effective null shows the muted Unknown, never a blank dd', async () => {
  const { main } = await loadedBody(
    windowsRow({ value: null, effective: null }),
  )
  const dd = ddOf(main, en('settings-folder'))
  expect(dd.textContent?.trim()).toBe(en('about-version-unknown'))
  expect(
    dd.classList.contains('muted') || dd.querySelector('.muted') !== null,
    'muted',
  ).toBe(true)
})

test('36 NS3b.4: no loopback note on the System page, whatever the path', async () => {
  const { main } = await loadedBody(
    windowsRow({
      value: '127.0.0.1:23600',
      effective: '127.0.0.1:23600',
    }),
  )
  expect(main.textContent).not.toContain(en('instance-address-local'))
  expect(
    main.querySelector('dl')!.nextElementSibling?.textContent?.trim(),
    'only the by-hand sentence after',
  ).toBe(en('settings-models-dir-by-hand'))
})

// ── NS3b.5: System, a refused folder ────────────────────────────────────

test('36 NS3b.5: a refused folder ("models") shows the effective path with no (default) and the Notice api-node-models-dir-refused as the dl\'s next sibling', async () => {
  const { main } = await loadedBody(
    windowsRow({
      value: 'models',
      effective: '/var/lib/private-ai/models',
      reason: { key: 'node-models-dir-refused', args: ['models'] },
    }),
  )
  const dd = ddOf(main, en('settings-folder'))
  expect(dd.textContent?.trim()).toBe('/var/lib/private-ai/models')
  expect(dd.textContent, 'no (default)').not.toContain(en('settings-default'))
  noticeAfter(
    main.querySelector('dl')!,
    en('api-node-models-dir-refused', 'models'),
  )
  expect(main.textContent).toContain(
    'ModelsDir in the [Node] section of manager.ini reads "models",',
  )
  expect(main.querySelectorAll('.notice').length, 'one notice').toBe(1)
})

test('36 NS3b.5: node-file-unreadable [manager.ini] shows Unknown and api-node-file-unreadable', async () => {
  const { main } = await loadedBody(
    windowsRow({
      value: null,
      effective: null,
      reason: { key: 'node-file-unreadable', args: ['manager.ini'] },
    }),
  )
  expect(ddOf(main, en('settings-folder')).textContent?.trim()).toBe(
    en('about-version-unknown'),
  )
  noticeAfter(
    main.querySelector('dl')!,
    en('api-node-file-unreadable', 'manager.ini'),
  )
})

test('36 NS3b.5: a reason key the page does not know shows api-other filled with the key', async () => {
  const { main } = await loadedBody(
    windowsRow({ reason: { key: 'something-new', args: ['x'] } }),
  )
  noticeAfter(main.querySelector('dl')!, en('api-other', 'something-new'))
})

// ── NS3b.6: Gateway loaded ──────────────────────────────────────────────

test('36 NS3b.6 (amended by 58 GS.1, GS.11, 60 CU.1, CU.4, 61 GK.1, GK.6): under the h1 a p.intro, the Switch, its hint and status, then one dl.assets with three rows Source, Address and Client base URL, then the keys card; the only h2 is the card title; only the Switch, the Change on Network link, the Copy button and the keys opener can take the focus', async () => {
  const { main } = await loaded(
    { gatewayKeys: () => reply(200, { keys: [] }) },
    GATEWAY,
  )
  await within(main).findByText(en('gateway-keys-empty'))
  const h1 = h1Of(main)
  expect(h1.textContent?.trim()).toBe(en('settings-gateway-title'))
  const rest = after(h1)
  expect(rest[0]!.tagName, 'a paragraph first').toBe('P')
  expect(rest[0]!.classList.contains('intro'), 'a p.intro').toBe(true)
  expect(rest[0]!.textContent?.trim()).toBe(en('settings-gateway-page-intro'))
  const list = main.querySelector('dl')!
  expect(list.classList.contains('assets'), 'dl.assets').toBe(true)
  expect(
    rowsOf(list).map(([t]) => t),
    'three rows, in order',
  ).toEqual([en('settings-source'), en('settings-address'), 'Client base URL'])
  expect(main.querySelectorAll('dl').length, 'one dl').toBe(1)
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.id),
    'the only h2 is the keys card title (61 GK.1)',
  ).toEqual(['gateway-keys-title'])
  expect(
    Array.from(
      main.querySelectorAll('a, button, input, select, textarea, [tabindex]'),
    )
      .filter((el) => el.closest('nav') === null)
      .filter((el) => el.tagName !== 'H1')
      .map((el) => el.id),
    'the Switch, then the link, then the Copy button, then the keys opener',
  ).toEqual([
    'settings-gateway-switch',
    'settings-gateway-address-change',
    'settings-gateway-client-url-copy',
    'gateway-keys-new',
  ])
})

// ── NS3b.7: Gateway's values ────────────────────────────────────────────

test.each([
  ['inactive', 'Stopped', 'shape-stopped'],
  ['active', 'Running', 'shape-running'],
  ['weird', 'Unknown (weird)', 'shape-stopped'],
])(
  '36 NS3b.7 (amended by 58 GS.2): state %s is no State row of the list; beside the Switch the state shows the hidden shape first, then the words %s',
  async (state, words, shape) => {
    const { main } = await loadedBody(
      { ...SETTINGS, gateway: { ...SETTINGS.gateway, state } },
      GATEWAY,
    )
    expect(
      rowsOf(main.querySelector('dl')!).map(([t]) => t),
      'no State row',
    ).not.toContain('State')
    const beside = main.querySelector('#settings-gateway-state')!
    const first = beside.firstElementChild
    expect(first?.classList.contains('shape'), 'the shape first').toBe(true)
    expect(first?.classList.contains(shape), `the ${shape} shape`).toBe(true)
    expect(first?.getAttribute('aria-hidden'), 'hidden').toBe('true')
    expect(beside.textContent?.trim(), 'the words').toBe(words)
  },
)

test.each([[true], [false]])(
  '36 NS3b.7 (amended by 58 GS.2): enabled %s: no Start at boot row; the Switch is checked as enabled',
  async (enabled) => {
    const { main } = await loadedBody(
      { ...SETTINGS, gateway: { ...SETTINGS.gateway, enabled } },
      GATEWAY,
    )
    expect(
      rowsOf(main.querySelector('dl')!).map(([t]) => t),
      'no Start at boot row',
    ).not.toContain(en('boot-label'))
    const input = main.querySelector<HTMLInputElement>(
      'input#settings-gateway-switch',
    )
    expect(input?.checked, 'the Switch').toBe(enabled)
  },
)

test('36 NS3b.7: Source manager reads settings-gateway-source-manager, not in .mono', async () => {
  const { main } = await loaded({}, GATEWAY)
  const dd = ddOf(main, en('settings-source'))
  expect(dd.textContent?.trim()).toBe(en('settings-gateway-source-manager'))
})

test('36 NS3b.7: any other source word is shown as sent, in .mono', async () => {
  const { main } = await loadedBody(
    { ...SETTINGS, gatewaySource: 'director' },
    GATEWAY,
  )
  const dd = ddOf(main, en('settings-source'))
  expect(dd.textContent?.trim()).toBe('director')
  expect(isMono(dd), '.mono').toBe(true)
})

test('36 NS3b.7: Address follows NS3.7: a file value in .mono with no (default); value null adds (default) in span.muted; effective null is the muted Unknown', async () => {
  const one = await loaded({}, GATEWAY)
  let dd = ddOf(one.main, en('settings-address'))
  expect(dd.textContent?.trim()).toBe('10.1.2.3:23600')
  expect(isMono(dd)).toBe(true)
  expect(dd.querySelector('.muted'), 'no (default)').toBeNull()
  cleanup()
  startAt('#/')
  const two = await loadedBody(
    settingsWith({
      'gateway.listen': { value: null, effective: '10.1.2.3:23600' },
    }),
    GATEWAY,
  )
  dd = ddOf(two.main, en('settings-address'))
  expect(dd.textContent).toBe(`10.1.2.3:23600 ${en('settings-default')}`)
  expect(dd.querySelector('span.muted')?.textContent).toBe(
    en('settings-default'),
  )
  cleanup()
  startAt('#/')
  const three = await loadedBody(
    settingsWith({ 'gateway.listen': { value: null, effective: null } }),
    GATEWAY,
  )
  dd = ddOf(three.main, en('settings-address'))
  expect(dd.textContent?.trim()).toBe(en('about-version-unknown'))
  expect(
    dd.classList.contains('muted') || dd.querySelector('.muted') !== null,
  ).toBe(true)
})

// ── NS3b.8: Gateway's address notes ─────────────────────────────────────

test('36 NS3b.8: a loopback address with node-listen-invalid shows the loopback note after the dl, then the Notice', async () => {
  const { main } = await loadedBody(
    settingsWith({
      'gateway.listen': {
        value: '127.0.0.1:80',
        effective: '127.0.0.1:80',
        reason: { key: 'node-listen-invalid', args: ['127.0.0.1:80'] },
      },
    }),
    GATEWAY,
  )
  const note = main.querySelector('dl')!.nextElementSibling!
  expect(note.tagName).toBe('P')
  expect(note.classList.contains('intro'), 'a p.intro').toBe(true)
  expect(note.textContent?.trim()).toBe(en('instance-address-local'))
  noticeAfter(note, en('api-node-listen-invalid', '127.0.0.1:80'))
})

test.each([
  ['127.0.0.1:23600', true],
  ['[::1]:23600', true],
  ['0.0.0.0:23600', false],
  ['10.1.2.3:23600', false],
])(
  '36 NS3b.8: a Gateway address of %s shows the loopback note: %s, and no Notice with no reason',
  async (address, note) => {
    const { main } = await loadedBody(
      settingsWith({
        'gateway.listen': { value: address, effective: address },
      }),
      GATEWAY,
    )
    const next = main.querySelector('dl')!.nextElementSibling
    if (note)
      expect(next?.textContent?.trim()).toBe(en('instance-address-local'))
    else
      expect(main.textContent, 'no note').not.toContain(
        en('instance-address-local'),
      )
    expect(main.querySelector('.notice'), 'no notice').toBeNull()
  },
)

// ── NS3b.9: Gateway not installed ───────────────────────────────────────

test('36 NS3b.9: not installed shows the h1, the page intro and settings-gateway-not-installed; no dl, note or Notice, whatever enabled, state and gatewaySource say', async () => {
  const { main } = await loadedBody(
    settingsWith(
      {
        'gateway.listen': {
          value: '127.0.0.1:80',
          effective: '127.0.0.1:80',
          reason: { key: 'node-listen-invalid', args: ['127.0.0.1:80'] },
        },
      },
      {
        gateway: { installed: false, enabled: true, state: 'active' },
        gatewaySource: 'director',
      },
    ),
    GATEWAY,
  )
  const rest = after(h1Of(main))
  expect(
    rest.map((e) => e.tagName),
    'the intro and one paragraph',
  ).toEqual(['P', 'P'])
  expect(rest[0]!.classList.contains('intro')).toBe(true)
  expect(rest[0]!.textContent?.trim()).toBe(en('settings-gateway-page-intro'))
  expect(rest[1]!.textContent?.trim()).toBe(
    en('settings-gateway-not-installed'),
  )
  expect(main.querySelector('dl'), 'no list').toBeNull()
  expect(main.querySelector('.notice'), 'no notice').toBeNull()
  const text = main.textContent ?? ''
  for (const hidden of [
    en('instance-address-local'),
    en('instance-state-active'),
    en('instances-boot-on'),
    'director',
  ])
    expect(text, `${hidden} is not shown`).not.toContain(hidden)
})

// ── NS3b.10: a Notice under a Value list ────────────────────────────────

test('36 NS3b.10: index.css has, right after the .assets + .intro rule, a comment citing NS3b.10 and .assets + .notice { margin-top: var(--space-3); }', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const at = css.indexOf('.assets + .intro {')
  expect(at, 'the .assets + .intro rule').toBeGreaterThan(-1)
  const end = css.indexOf('}', at)
  const rest = css.slice(end + 1)
  const m = /^\s*\/\*([\s\S]*?)\*\/\s*\.assets \+ \.notice\s*\{([^}]*)\}/.exec(
    rest,
  )
  expect(
    m,
    'the next thing after the rule is a comment, then .assets + .notice',
  ).not.toBeNull()
  expect(m![1], 'the comment cites the criterion').toContain('NS3b.10')
  expect(
    m![2]!
      .split(';')
      .map((d) => d.trim())
      .filter(Boolean),
    'one declaration',
  ).toEqual(['margin-top: var(--space-3)'])
  expect(
    css.split('.assets + .notice').length,
    'the selector once in the sheet',
  ).toBe(2)
})
