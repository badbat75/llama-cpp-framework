// fe/src/GatewayNav78.test.tsx
// Brief 78 (fe/briefs/78-gateway-under-node.md), slice GN: the Gateway entry
// moves from the Settings group to the node's name, as the first item of the
// node's nested list, above the instances. "78 GN.n" is the brief's criterion
// n. Where a test is green before the slice (a guard, the read rules and the
// current page brief 62 already set), its title says so.
//
// Helpers follow fe/src/SettingsGatewayMenu62.test.tsx (the read rules) and
// fe/src/NodeNav.test.tsx (the node's nested list): a test file imports no
// other test file, so they are copied here.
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
  before,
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
const GATEWAY_HREF = '#/settings/gateway'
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
async function open(options: BffOptions = {}, hash = '#/') {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  const nav = await screen.findByRole('navigation', {
    name: en('nav-label'),
  })
  return { bff, nav }
}

/** The node's nested list: the `ul` named by the node link (`nav-host`). */
const hostList = (nav: HTMLElement): HTMLUListElement | null =>
  nav.querySelector('ul[aria-labelledby="nav-host"]')

/** The Gateway line, wherever it sits: the link to the Gateway page. */
const gatewayLink = (nav: HTMLElement): HTMLAnchorElement | null =>
  nav.querySelector(`a[href="${GATEWAY_HREF}"]`)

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

/** lucide-static 1.74.0 icons/waypoints.svg, the Gateway line's icon (HearthIcons). */
const WAYPOINTS: Array<[string, Record<string, string>]> = [
  ['path', { d: 'm10.586 5.414-5.172 5.172' }],
  ['path', { d: 'm18.586 13.414-5.172 5.172' }],
  ['path', { d: 'M6 12h12' }],
  ['circle', { cx: '12', cy: '20', r: '2' }],
  ['circle', { cx: '12', cy: '4', r: '2' }],
  ['circle', { cx: '20', cy: '12', r: '2' }],
  ['circle', { cx: '4', cy: '12', r: '2' }],
]

/** `[tag, every attribute]` of an element: the shape of one child of an icon. */
function childOf(el: Element): [string, Record<string, string>] {
  return [
    el.tagName.toLowerCase(),
    Object.fromEntries([...el.attributes].map((a) => [a.name, a.value])),
  ]
}

// ── GN.1: place ─────────────────────────────────────────────────────────

test("78 GN.1: gateway shown, the node's nested list holds the Gateway line as its first item, before the instance links, in the node's own li", async () => {
  const { nav } = await open({ navGateway: reply(200, INSTALLED) })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  const list = hostList(nav)
  expect(list, "the node's nested list is there").not.toBeNull()
  expect(
    Array.from(list!.children).map((li) =>
      li.querySelector('a')?.getAttribute('href'),
    ),
    'Gateway first, then the instances in their order',
  ).toEqual([GATEWAY_HREF, '#/instances/default', '#/instances/coder'])
  const node = nav.querySelector('a#nav-host')!
  const gateway = gatewayLink(nav)!
  const nodeLi = node.closest('li')!
  expect(
    nodeLi.contains(gateway.closest('li')),
    "the line sits in the node's own li, not in a list of its own",
  ).toBe(true)
  expect(
    list!.closest('li'),
    'the nested list is not wrapped in its own li',
  ).toBe(nodeLi)
})

test('78 GN.1: a node with no instance and the gateway shown has the nested list with the Gateway line alone', async () => {
  const { nav } = await open({
    navGateway: reply(200, INSTALLED),
    instances: [],
  })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  const list = hostList(nav)
  expect(
    list,
    'the nested list is there though the node has no instance',
  ).not.toBeNull()
  expect(
    Array.from(list!.querySelectorAll('a')).map((a) => a.getAttribute('href')),
    'the Gateway line alone',
  ).toEqual([GATEWAY_HREF])
})

// ── GN.2: hidden means absent ───────────────────────────────────────────

test('78 GN.2 (guard, green before the slice): installed false and no instance, the Gateway line is absent and the node has no nested list, nothing hidden', async () => {
  const { bff, nav } = await open({
    navGateway: reply(200, NOT_INSTALLED),
    instances: [],
  })
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no Gateway link',
  ).toBeNull()
  expect(hostList(nav), 'no nested list').toBeNull()
  expect(
    nav.querySelector(
      'li[hidden], li[aria-hidden="true"], a[hidden], a[aria-hidden="true"]',
    ),
    'nothing hidden',
  ).toBeNull()
})

test('78 GN.2 (guard, green before the slice): while the read is pending the line is absent, and it appears when the read answers installed', async () => {
  const h = held()
  const { bff, nav } = await open({ navGateway: h.answer, instances: [] })
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no line while pending',
  ).toBeNull()
  expect(hostList(nav), 'no nested list while pending').toBeNull()
  await act(async () => {
    h.resolve(reply(200, INSTALLED))
  })
  await screen.findByRole('link', { name: GATEWAY_LINK })
})

// ── GN.3: look ──────────────────────────────────────────────────────────

test("78 GN.3: the Gateway line has the waypoints icon, aria-hidden, first, then the words Gateway, in the node's nested list", async () => {
  await open({ navGateway: reply(200, INSTALLED) })
  const gateway = await screen.findByRole('link', { name: GATEWAY_LINK })
  expect(
    gateway.closest('ul[aria-labelledby="nav-host"]'),
    "the line sits in the nested list, with the instance links' indent",
  ).not.toBeNull()
  const icon = gateway.children[0]
  expect(icon?.tagName.toLowerCase(), 'the icon is an svg').toBe('svg')
  expect(icon?.classList.contains('icon'), 'the class the sheet sizes').toBe(
    true,
  )
  expect(icon?.getAttribute('aria-hidden'), 'decorative').toBe('true')
  expect([...icon!.children].map(childOf), 'the waypoints shape').toEqual(
    WAYPOINTS,
  )
  expect(
    gateway.textContent?.replace(/\s+/g, ' ').trim(),
    'the icon then the words Gateway',
  ).toBe(GATEWAY_LINK)
  expect(
    gateway.getAttribute('aria-label'),
    'named by its text, no aria-label',
  ).toBeNull()
})

// ── GN.4: Settings leaves it out ────────────────────────────────────────

test('78 GN.4: the Settings list holds two li, Network then System, with the gateway shown, and keeps its label', async () => {
  const { bff, nav } = await open({ navGateway: reply(200, INSTALLED) })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  await quiet(bff)
  const list = nav.querySelector('ul[aria-labelledby="nav-settings"]')
  expect(list, 'the Settings list').not.toBeNull()
  expect(
    Array.from(list!.children).map((li) => li.tagName),
    'two li',
  ).toEqual(['LI', 'LI'])
  expect(
    Array.from(list!.querySelectorAll('a')).map((a) => a.getAttribute('href')),
    'Network then System',
  ).toEqual(['#/settings/network', '#/settings/system'])
  expect(
    list!.querySelector(`a[href="${GATEWAY_HREF}"]`),
    'no Gateway entry in Settings',
  ).toBeNull()
  expect(
    document.getElementById('nav-settings')?.textContent,
    'the group keeps its label',
  ).toBe(en('nav-settings'))
})

// ── GN.5: current page ──────────────────────────────────────────────────

test('78 GN.5: at #/settings/gateway with the line shown, the line is the current page, exactly one nav link is, and neither the node nor a Settings link is', async () => {
  const { bff, nav } = await open(
    { navGateway: reply(200, INSTALLED) },
    GATEWAY_HREF,
  )
  const gateway = await screen.findByRole('link', { name: GATEWAY_LINK })
  await waitFor(() =>
    expect(
      gateway.getAttribute('aria-current'),
      'the line is the current page',
    ).toBe('page'),
  )
  await quiet(bff)
  const currents = Array.from(nav.querySelectorAll('a[aria-current]'))
  expect(currents, 'exactly one nav link is current').toHaveLength(1)
  expect(currents[0]).toBe(gateway)
  expect(
    nav.querySelector('a#nav-host')?.hasAttribute('aria-current'),
    'the node link is not current',
  ).toBe(false)
  expect(
    nav.querySelector('ul[aria-labelledby="nav-settings"] a[aria-current]'),
    'no Settings link is current',
  ).toBeNull()
})

test('78 GN.5 (guard, green before the slice): at #/settings/gateway with the line absent, the page keeps its not-installed view and no nav link is the current page', async () => {
  const { bff, nav } = await open(
    {
      settings: settingsWith({}, { gateway: NOT_INSTALLED }),
      navGateway: reply(200, NOT_INSTALLED),
    },
    GATEWAY_HREF,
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
    'no nav link is the current page',
  ).toHaveLength(0)
})

// ── GN.6: reads ─────────────────────────────────────────────────────────

test('78 GN.6 (guard, green before the slice): one read per session, none on a page change or opening Settings or the Gateway page, a new one after sign-out and sign-in; a failing read signs nobody out', async () => {
  const { bff } = await open()
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'the nav reads once').toHaveLength(1)
  for (const hash of [
    '#/settings/network',
    '#/settings/system',
    GATEWAY_HREF,
    '#/about',
  ]) {
    navigate(hash)
    await quiet(bff)
  }
  expect(bff.to('GET', GATEWAY), 'no read on a page change').toHaveLength(1)
  signOut()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  await signInAs('alice')
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  expect(bff.to('GET', GATEWAY), 'one read for each session').toHaveLength(2)
  cleanup()
  const failing = await open({
    navGateway: () => reply(401, { key: 'session-required', args: [] }),
  })
  await quiet(failing.bff)
  expect(
    failing.bff.to('GET', GATEWAY),
    'the failing read was sent once',
  ).toHaveLength(1)
  expect(
    screen.queryByRole('heading', { level: 1, name: en('signin-title') }),
    'no sign-in page',
  ).toBeNull()
  expect(
    screen.queryByRole('button', { name: en('session-sign-out') }),
    'still signed in',
  ).not.toBeNull()
})

// ── GN.7: keyboard and screen reader ────────────────────────────────────

test("78 GN.7: in the Nodes group the tab order is the node link, Gateway, each instance link in the list's order, then the Profiles group", async () => {
  const { nav } = await open({ navGateway: reply(200, INSTALLED) })
  const gateway = await screen.findByRole('link', { name: GATEWAY_LINK })
  const node = nav.querySelector('a#nav-host')!
  const first = nav.querySelector('a[href="#/instances/default"]')!
  const second = nav.querySelector('a[href="#/instances/coder"]')!
  const profiles = nav.querySelector('a[href="#/profiles/instance"]')!
  expect(before(node, gateway), 'the node link leads').toBe(true)
  expect(before(gateway, first), 'Gateway before the first instance').toBe(true)
  expect(before(gateway, second), 'Gateway before the second instance').toBe(
    true,
  )
  expect(
    before(second, profiles),
    'the instances end, then the Profiles group',
  ).toBe(true)
})

test('78 GN.7: the nested list is named by the node link and its item count includes the Gateway line beside the instances', async () => {
  const { nav } = await open({ navGateway: reply(200, INSTALLED) })
  await screen.findByRole('link', { name: GATEWAY_LINK })
  const lists = within(nav).getAllByRole('list', { name: en('nav-this-node') })
  expect(lists, "one list carries the node's name").toHaveLength(1)
  const list = lists[0]!
  expect(list.getAttribute('aria-labelledby'), 'named by the node link').toBe(
    'nav-host',
  )
  expect(
    Array.from(list.querySelectorAll(':scope > li')),
    'the Gateway line and the two instances',
  ).toHaveLength(3)
  expect(
    list.querySelector(':scope > li > a')?.getAttribute('href'),
    'the Gateway line leads',
  ).toBe(GATEWAY_HREF)
})

// ── GN.8: narrow widths ─────────────────────────────────────────────────

test('78 GN.8 (guard, green before the slice): at a narrow width an open menu gets the line when its read lands, and stays open with the focus on the Menu button', async () => {
  vi.spyOn(window, 'innerWidth', 'get').mockReturnValue(800)
  const h = held()
  const { bff } = await open({ navGateway: h.answer })
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 1,
    name: en('overview-title'),
  })
  const button = screen.getByRole('button', { name: en('nav-menu') })
  act(() => button.focus())
  fireEvent.click(button)
  expect(button.getAttribute('aria-expanded'), 'open').toBe('true')
  await quiet(bff)
  expect(
    screen.queryByRole('link', { name: GATEWAY_LINK }),
    'no line while the read is pending',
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
