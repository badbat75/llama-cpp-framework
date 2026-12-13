// fe/src/SettingsGatewayMenu62.test.tsx
// Brief 62 (fe/briefs/62-gateway-menu-entry.md), slice GE: the nav's Gateway
// entry is in the nav only on a node with a gateway, the nav reads
// GET /api/gateway/enabled once per session, and Settings > Network has no
// gateway section without one. "62 GE.n" is the brief's criterion n.
// Brief 78 (fe/briefs/78-gateway-under-node.md) moved the entry from the
// Settings list to the node's nested list: where a test pinned the Settings
// list's three li or the entry's place after System, it now pins the nested
// list (78 GN.1, GN.4).
// Where a test is green before the slice (a guard), its title says so.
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
  settingsWith,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const GATEWAY = '/api/gateway/enabled'
const GATEWAY_LINK = en('nav-node-gateway')
const NOT_INSTALLED = { installed: false, enabled: false, state: 'inactive' }
const INSTALLED = { installed: true, enabled: false, state: 'inactive' }

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = '#/settings/network') {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  return { bff, nav: screen.getByRole('navigation', { name: en('nav-label') }) }
}

/** The Settings group's list: the nav's `ul` labelled by the group's name. */
const settingsList = (): HTMLElement =>
  screen.getByRole('list', { name: en('nav-settings') })

/** The text of each entry of the Settings list, in order. */
const settingsNames = (): string[] =>
  Array.from(settingsList().querySelectorAll('li')).map(
    (li) => li.textContent?.trim() ?? '',
  )

/** The sign-in form's parts, once the sign-in page is up. */
async function signInAs(user: string) {
  const main = screen.getByRole('main')
  const username = (await within(main).findByRole('textbox', {
    name: en('signin-username'),
  })) as HTMLInputElement
  const password = within(main).getByLabelText(en('signin-password'), {
    selector: 'input',
  }) as HTMLInputElement
  fireEvent.change(username, { target: { value: user } })
  fireEvent.change(password, { target: { value: 'hunter2' } })
  fireEvent.click(
    within(main).getByRole('button', { name: en('signin-submit') }),
  )
}

/** Signs out from the banner, as a visitor does. */
function signOut() {
  fireEvent.click(
    within(screen.getByRole('banner')).getByRole('button', {
      name: en('session-sign-out'),
    }),
  )
}

// ── GE.1: one read per session ──────────────────────────────────────────

test('62 GE.1: one read per session: the nav reads the gateway once, and a Settings page change sends no more', async () => {
  const { bff } = await open()
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'the nav reads once').toHaveLength(1)
  navigate('#/settings/system')
  await quiet(bff)
  navigate('#/settings/gateway')
  await quiet(bff)
  navigate('#/about')
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'no read on a page change').toHaveLength(1)
})

test('62 GE.1: a sign-out and a sign-in read the gateway again, as the same user', async () => {
  const { bff } = await open()
  await quiet(bff)
  signOut()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  await signInAs('alice')
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'one read for each session').toHaveLength(2)
})

test('62 GE.1: a 401 on the nav read signs nobody out and moves no focus; the entry stays out', async () => {
  const { bff } = await open({
    navGateway: () => reply(401, { key: 'session-required', args: [] }),
  })
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'the read was sent once').toHaveLength(1)
  expect(
    screen.queryByRole('button', { name: en('session-sign-out') }),
    'still signed in',
  ).not.toBeNull()
  expect(
    screen.queryByRole('heading', { level: 1, name: en('signin-title') }),
    'no sign-in page',
  ).toBeNull()
})

// ── GE.2: shown or hidden ───────────────────────────────────────────────

test("62 GE.2 (amended by 78 GN.1, GN.4): installed true, the entry leads the node's nested list, and the Settings list keeps Network and System", async () => {
  const { bff, nav } = await open({ navGateway: reply(200, INSTALLED) })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  await quiet(bff)
  expect(settingsNames(), 'two entries in order').toEqual([
    en('nav-settings-network'),
    en('nav-settings-system'),
  ])
  const hostList = nav.querySelector('ul[aria-labelledby="nav-host"]')
  expect(hostList, "the node's nested list is there (78 GN.1)").not.toBeNull()
  expect(
    hostList!.querySelector('li')?.querySelector('a')?.getAttribute('href'),
    "the entry is its first li's link, to the page",
  ).toBe('#/settings/gateway')
  expect(
    hostList!.querySelector('li')?.querySelector('a')?.textContent?.trim(),
    'and named Gateway',
  ).toBe(GATEWAY_LINK)
})

test('62 GE.2: installed false, the entry is absent', async () => {
  const { bff } = await open({ navGateway: reply(200, NOT_INSTALLED) })
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no Gateway link',
  ).toBeNull()
})

test('62 GE.2: while the read is pending the entry is absent, and it appears when the read answers installed', async () => {
  const h = held()
  const { bff } = await open({ navGateway: h.answer })
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no Gateway link while pending',
  ).toBeNull()
  await act(async () => {
    h.resolve(reply(200, INSTALLED))
  })
  await screen.findByRole('link', { name: GATEWAY_LINK })
})

test.each([
  ['a 503', () => reply(503, { key: 'client-unavailable', args: [] })],
  ['a 502', () => reply(502, { key: 'client-other', args: [] })],
  ['a body without installed', () => reply(200, { enabled: true })],
  ['a body that is not JSON', () => reply(200, 'secret-detail')],
  ['a network failure', () => Promise.reject(new TypeError('Failed to fetch'))],
])(
  '62 GE.2 (guard, green before the slice): %s on the read, the entry is shown',
  async (_what, navGateway) => {
    const { bff } = await open({ navGateway })
    await screen.findByRole('link', { name: GATEWAY_LINK })
    await quiet(bff)
    expect(
      screen.queryByRole('link', { name: GATEWAY_LINK }),
      'the entry stays, so the page stays reachable',
    ).not.toBeNull()
  },
)

test('62 GE.2 (guard, green before the slice): a read answered for a session that ended is ignored; the next session shows its own answer', async () => {
  const first = held()
  const { bff } = await open({
    navGateway: first.answer,
    gatewayEnabled: reply(200, INSTALLED),
    signIn: () => reply(200, { user: 'bob' }),
  })
  signOut()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  await signInAs('bob')
  await screen.findByRole('button', { name: en('session-sign-out') })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  await act(async () => {
    first.resolve(reply(200, NOT_INSTALLED))
  })
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'the old answer is ignored',
  ).not.toBeNull()
})

// ── GE.3: hidden means absent ───────────────────────────────────────────

test('62 GE.3: hidden means absent: with the gateway not installed the Settings list holds two li, Network then System, with no hidden item', async () => {
  const { bff } = await open({ navGateway: reply(200, NOT_INSTALLED) })
  await quiet(bff)
  expect(
    settingsList().querySelectorAll('li'),
    'two li, the hidden one not rendered',
  ).toHaveLength(2)
  expect(settingsNames()).toEqual([
    en('nav-settings-network'),
    en('nav-settings-system'),
  ])
  expect(
    settingsList().querySelector('li[hidden], li[aria-hidden="true"]'),
    'no hidden or aria-hidden entry',
  ).toBeNull()
  expect(
    document.getElementById('nav-settings')?.textContent,
    'the group keeps its label',
  ).toBe(en('nav-settings'))
})

// ── GE.4: keyboard and screen reader ────────────────────────────────────

test('62 GE.4 (amended by 78 GN.1): without the entry the links run Network, System, About; with it, the entry leads the nested list and the Settings pair stays before Logs and About', async () => {
  const absent = await open({ navGateway: reply(200, NOT_INSTALLED) })
  await quiet(absent.bff)
  const without = within(absent.nav)
    .getAllByRole('link')
    .map((a) => a.textContent?.trim())
  expect(without.slice(-4), 'the last four links').toEqual([
    en('nav-settings-network'),
    en('nav-settings-system'),
    en('nav-logs'),
    en('nav-about'),
  ])
  cleanup()
  const shown = await open({ navGateway: reply(200, INSTALLED) })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  const withIt = within(shown.nav)
    .getAllByRole('link')
    .map((a) => a.textContent?.trim())
  expect(
    withIt.slice(-4),
    'the last four links, Gateway no longer among them',
  ).toEqual([
    en('nav-settings-network'),
    en('nav-settings-system'),
    en('nav-logs'),
    en('nav-about'),
  ])
  expect(
    shown.nav.querySelector('ul[aria-labelledby="nav-host"] li a'),
    'the entry leads the nested list instead (78 GN.1)',
  ).not.toBeNull()
})

// ── GE.5: the menu at narrow widths ─────────────────────────────────────

test('62 GE.5: at a narrow width an open menu gets the entry when its read lands, and stays open with the focus on the Menu button', async () => {
  vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800)
  const h = held()
  const { bff } = await open({ navGateway: h.answer })
  // The page's arrival (its h1) lands before the Menu button is used: the
  // hashchange of `navigate` is asynchronous in jsdom.
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 1,
    name: en('settings-network-title'),
  })
  const button = screen.getByRole('button', { name: en('nav-menu') })
  act(() => button.focus())
  fireEvent.click(button)
  expect(button.getAttribute('aria-expanded')).toBe('true')
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no Gateway link while the read is pending',
  ).toBeNull()
  await act(async () => {
    h.resolve(reply(200, INSTALLED))
  })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  expect(button.getAttribute('aria-expanded'), 'still open').toBe('true')
  expect(document.activeElement, 'the focus stays on the Menu button').toBe(
    button,
  )
})

// ── GE.6: the current page ──────────────────────────────────────────────

test('62 GE.6: at #/settings/gateway with the gateway not installed the page keeps its not-installed view, and no nav link is the current page', async () => {
  const { bff, nav } = await open(
    {
      settings: settingsWith({}, { gateway: NOT_INSTALLED }),
      navGateway: reply(200, NOT_INSTALLED),
    },
    '#/settings/gateway',
  )
  await within(screen.getByRole('main')).findByText(
    en('settings-gateway-not-installed'),
  )
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no Gateway link',
  ).toBeNull()
  expect(
    nav.querySelectorAll('[aria-current]'),
    'no link is the current page',
  ).toHaveLength(0)
})

test('62 GE.6 (guard, green before the slice): at #/settings/gateway with the gateway installed, the entry is the current page', async () => {
  const { bff, nav } = await open(
    { navGateway: reply(200, INSTALLED) },
    '#/settings/gateway',
  )
  await screen.findByRole('link', { name: GATEWAY_LINK })
  await quiet(bff)
  expect(
    nav
      .querySelector(`a[href="#/settings/gateway"]`)
      ?.getAttribute('aria-current'),
  ).toBe('page')
})

// ── GE.7: Settings > Network ────────────────────────────────────────────

test('62 GE.7 (replaces 36 NS3.10): with the gateway not installed Settings > Network has no gateway section: the h2s are Web UI and Instances, and no not-installed paragraph', async () => {
  const { bff } = await open({
    settings: settingsWith({}, { gateway: NOT_INSTALLED }),
  })
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  await quiet(bff)
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.textContent?.trim()),
    'the sections of the page',
  ).toEqual([en('settings-web-title'), en('settings-instances-title')])
  expect(
    within(main).queryByText(en('settings-gateway-settings-intro')),
    'no intro of the gateway section',
  ).toBeNull()
  expect(
    within(main).queryByText(en('settings-gateway-not-installed')),
    'no not-installed paragraph',
  ).toBeNull()
})

test('62 GE.7 (amended by 68 GQ.11): with the gateway installed Settings > Network still has no gateway section: Web UI then Instances', async () => {
  const { bff } = await open({
    settings: settingsWith({}, { gateway: INSTALLED }),
  })
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  await quiet(bff)
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.textContent?.trim()),
  ).toEqual([en('settings-web-title'), en('settings-instances-title')])
})
