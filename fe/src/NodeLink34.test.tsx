// fe/src/NodeLink34.test.tsx
// Brief 34 (fe/briefs/34-node-link.md), slice NL: the node's name is the link to
// its page, the page's h1 is the name, and the entry "Node info" goes. Criteria
// NL.1 to NL.12. The tests that the brief's section 6 names beside these (the
// nav order lists, the titles, the texts through en()) are changed in their own
// files; this one pins the new shape directly.
//
// The app is rendered whole against the fake bff. jsdom draws no boxes, so the
// style of NL.8 is pinned in the stylesheet text (read as the other CSS pins
// read it) and the wrapping of a 63-character name at 320 px and 200 % is the
// designer's UX pass (brief section 6).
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
import strings from './strings/en_US.json'
import {
  HOST_FAILURES,
  NODE,
  VERSION_HOST,
  arrived,
  en,
  fakeBff,
  held,
  isHidden,
  navigate,
  quiet,
  reply,
  settled,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

const TWO: Instance[] = [
  {
    id: 'default',
    label: 'default',
    engine: 'llama.cpp',
    state: 'active',
    serverProfile: 'qwen-27b',
  },
  {
    id: 'coder',
    label: 'coder',
    engine: 'llama.cpp',
    state: 'inactive',
    serverProfile: null,
  },
]

/** The gateway reply that hides the nav's Gateway line: `installed: false` is
 * the only one that does (brief 62 GE.2, 78 GN.2), the fake's default reply
 * shows it, so a test pinning the nested list absent with no instance pins this
 * through `navGateway`. */
const NOT_INSTALLED = { installed: false, enabled: false, state: 'inactive' }

// ── Helpers ─────────────────────────────────────────────────────────────────

const navOf = async (): Promise<HTMLElement> =>
  (await screen.findByRole('navigation', {
    name: en('nav-label'),
  })) as HTMLElement

const navLinks = (nav: HTMLElement): HTMLAnchorElement[] =>
  Array.from(nav.querySelectorAll('a'))

const byId = (id: string): HTMLElement | null => document.getElementById(id)

/** The nav element, without waiting (the fake clock stops `findBy`). */
const navEl = (): HTMLElement | null =>
  screen.queryByRole('navigation', { name: en('nav-label') })

const words = (el: Element | null): string =>
  (el?.textContent ?? '').replace(/\s+/g, ' ').trim()

/** The host link, once the read has put its name (or the fallback) on it. */
async function hostLink(nav: HTMLElement, name: string): Promise<HTMLElement> {
  return (await within(nav).findByRole('link', { name })) as HTMLElement
}

/** The app, signed in, with the host link named `name` on screen. */
async function open(options: BffOptions = {}, name: string = NODE.name) {
  const bff = fakeBff(options)
  render(<App />)
  const nav = await navOf()
  await hostLink(nav, name)
  return { bff, nav }
}

/** The focusable elements, in document order. */
function tabbable(): HTMLElement[] {
  return [
    ...document.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ].filter(
    (el) =>
      !(el as HTMLButtonElement).disabled &&
      el.getAttribute('tabindex') !== '-1' &&
      !isHidden(el) &&
      el.closest('dialog:not([open])') === null,
  )
}

/** The lucide-static 1.74.0 `computer` shape, the children in file order. */
const COMPUTER: Array<[string, Record<string, string>]> = [
  ['path', { d: 'M12 18h6' }],
  ['path', { d: 'M6 18h.01' }],
  ['path', { d: 'M8 6h1' }],
  ['rect', { x: '2', y: '14', width: '20', height: '8', rx: '2' }],
  ['rect', { x: '4', y: '2', width: '16', height: '12', rx: '2' }],
]

/** The sign-in page of `main`, once it is there. */
async function signInPage(main: HTMLElement): Promise<HTMLElement> {
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
  return main
}

/** Fills the sign-in form of `scope` as `user` and submits it. */
async function signIn(scope: HTMLElement, user: string) {
  const name = await within(scope).findByRole('textbox', {
    name: en('signin-username'),
  })
  fireEvent.change(name, { target: { value: user } })
  fireEvent.change(
    within(scope).getByLabelText(en('signin-password'), { selector: 'input' }),
    { target: { value: 'hunter2' } },
  )
  fireEvent.click(
    within(scope).getByRole('button', { name: en('signin-submit') }),
  )
}

/** The sign-in of a POST body, as the app sends it (session.ts). */
const asPosted = (init?: RequestInit): Response =>
  reply(200, {
    user: String(
      (JSON.parse(String(init?.body ?? '{}')) as { username?: string })
        .username ?? '',
    ),
  })

// ── NL.1 Structure ──────────────────────────────────────────────────────────

test('NL.1: the Nodes list holds one item: the host link to #/node first, then the instance list it names; no paragraph, button or disclosure', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  // 78 GN.1: the Gateway entry lands under the node after the nav's read.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  const nodes = nav.querySelector('ul[aria-labelledby="nav-nodes"]')
  expect(nodes, 'the Nodes list is there').not.toBeNull()
  expect(
    Array.from(nodes!.children).map((el) => el.tagName),
    'one item in the Nodes list',
  ).toEqual(['LI'])
  const host = byId('nav-host')
  expect(host?.tagName, 'the host is a link, not a paragraph').toBe('A')
  expect(host?.getAttribute('href'), 'it leads to the node page').toBe('#/node')
  expect(host?.hasAttribute('class'), 'no class of its own (NL.8)').toBe(false)
  expect(
    nodes!.children[0]!.firstElementChild,
    'the host link leads the item',
  ).toBe(host)
  const list = nodes!.children[0]!.querySelector(
    ':scope > ul[aria-labelledby="nav-host"]',
  )
  expect(list, 'the instance list is named by the host link').not.toBeNull()
  for (const li of Array.from(list!.children)) {
    expect(li.tagName, 'an item of the instance list').toBe('LI')
    expect(
      Array.from(li.children).map((el) => el.tagName),
      'one link and nothing else',
    ).toEqual(['A'])
  }
  expect(
    Array.from(list!.querySelectorAll('a')).map((a) => a.getAttribute('href')),
    'the Gateway line leads, then one link per instance in the manager order',
  ).toEqual(['#/settings/gateway', '#/instances/default', '#/instances/coder'])
  expect(
    nav.querySelectorAll('p#nav-host').length,
    'no paragraph for the host',
  ).toBe(0)
  expect(
    nav.querySelectorAll('button, [aria-expanded]').length,
    'no button and no disclosure in the nav',
  ).toBe(0)
  expect(
    nav.querySelectorAll('a[href="#/node"]').length,
    'exactly one link to the node page',
  ).toBe(1)
})

test('NL.1: with no instance to list the host link stands alone, with no list under it', async () => {
  // 78 GN.1: the nested list is also drawn when the gateway is shown, so the
  // no-instance case pins the gateway not installed to keep the list absent.
  const { bff, nav } = await open({
    version: VERSION_HOST,
    instances: [],
    navGateway: reply(200, NOT_INSTALLED),
  })
  await quiet(bff)
  expect(byId('nav-host')?.tagName).toBe('A')
  expect(
    nav.querySelector('ul[aria-labelledby="nav-host"]'),
    'no list at all',
  ).toBeNull()
})

// ── NL.2 The link ───────────────────────────────────────────────────────────

test('NL.2: the link holds a decorative computer icon, then span.nav-instance with the host name alone; the instance list is named by the same name', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  const host = byId('nav-host')!
  const kids = Array.from(host.children)
  expect(
    kids.map((el) => el.tagName),
    'an svg, then a span',
  ).toEqual(['svg', 'SPAN'])
  const icon = kids[0]!
  expect(icon.classList.contains('icon'), 'the class the sheet sizes').toBe(
    true,
  )
  expect(icon.getAttribute('aria-hidden'), 'decorative').toBe('true')
  expect(
    Array.from(icon.children).map((el) => [
      el.tagName.toLowerCase(),
      Object.fromEntries(
        Array.from(el.attributes).map((a) => [a.name, a.value]),
      ),
    ]),
    'the lucide computer shape',
  ).toEqual(COMPUTER)
  expect(kids[1]!.classList.contains('nav-instance'), 'the words').toBe(true)
  expect(words(kids[1]!), 'the host name alone').toBe(NODE.name)
  expect(
    within(nav).getByRole('link', { name: NODE.name }),
    'the accessible name is the host name',
  ).toBe(host)
  expect(
    within(nav).getByRole('list', { name: NODE.name }),
    'the instance list takes its name from it',
  ).toBe(nav.querySelector('ul[aria-labelledby="nav-host"]'))
})

test('NL.2: the link keeps its element and its focus when the read puts the name on it', async () => {
  const h = held()
  const { nav } = await open({ version: h.answer }, en('nav-this-node'))
  const link = byId('nav-host')!
  link.focus()
  expect(document.activeElement, 'focused before the name lands').toBe(link)
  h.resolve(reply(200, VERSION_HOST))
  await hostLink(nav, NODE.name)
  expect(byId('nav-host'), 'the same element').toBe(link)
  expect(document.activeElement, 'the focus stays on it').toBe(link)
})

// ── NL.3 Name unknown ───────────────────────────────────────────────────────

test('NL.3: while the version read is open the link reads "This node", leads to #/node and opens the page, whose h1 reads the same words', async () => {
  const h = held()
  await open({ version: h.answer }, en('nav-this-node'))
  const link = byId('nav-host')!
  expect(words(link), 'the fallback').toBe(en('nav-this-node'))
  expect(link.getAttribute('href')).toBe('#/node')
  fireEvent.click(link)
  const h1 = await screen.findByRole('heading', {
    level: 1,
    name: en('nav-this-node'),
  })
  await arrived(h1 as HTMLElement, en('page-title', en('nav-this-node')))
})

test('NL.3: after each failure of the host read the link reads "This node" and leads to #/node', async () => {
  for (const [what, answer] of HOST_FAILURES) {
    // Not the Overview: its own read signs the session out on a 401 (13 N.3).
    startAt('#/profiles/model')
    const { nav } = await open(
      { version: answer, instances: TWO },
      en('nav-this-node'),
    )
    const link = byId('nav-host')!
    expect(words(link), `after ${what}`).toBe(en('nav-this-node'))
    expect(link.getAttribute('href'), `after ${what}: the page`).toBe('#/node')
    // The instance list comes with its read (34 NL.1), so it is waited for.
    await within(nav).findByRole('list', { name: en('nav-this-node') })
    cleanup()
  }
})

test("NL.3: a sign-out and a sign-in as another user bring the fallback back until that session's read answers", async () => {
  startAt('#/profiles/model')
  const h = held()
  let reads = 0
  fakeBff({
    version: () => {
      reads += 1
      return reads === 1 ? reply(200, VERSION_HOST) : h.answer()
    },
    session: 'signed-out',
    signIn: asPosted,
  })
  render(<App />)
  await signIn(await signInPage(screen.getByRole('main')), 'alice')
  let nav = await navOf()
  await hostLink(nav, NODE.name)
  fireEvent.click(
    await screen.findByRole('button', { name: en('session-sign-out') }),
  )
  await signInPage(screen.getByRole('main'))
  await signIn(screen.getByRole('main'), 'bob')
  nav = await navOf()
  await hostLink(nav, en('nav-this-node'))
  expect(words(byId('nav-host')), "bob's read is still open").toBe(
    en('nav-this-node'),
  )
  h.resolve(reply(200, VERSION_HOST))
  await hostLink(nav, NODE.name)
})

// ── NL.4 No instances ───────────────────────────────────────────────────────

test('NL.4: with the list read pending, failed before any answer, or answering [], the host link stays and no list is drawn', async () => {
  const pending = held()
  const cases: Array<[string, BffOptions]> = [
    ['pending', { instances: pending.answer }],
    [
      '503 with no earlier answer',
      {
        instances: () => reply(503, { key: 'client-unavailable', args: [] }),
      },
    ],
    ['an empty list', { instances: [] }],
  ]
  for (const [what, extra] of cases) {
    // 78 GN.1: the nested list is also drawn when the gateway is shown, so each
    // case pins the gateway not installed to keep the list absent.
    const { bff, nav } = await open({
      version: VERSION_HOST,
      navGateway: reply(200, NOT_INSTALLED),
      ...extra,
    })
    await quiet(bff)
    expect(byId('nav-host')?.tagName, `${what}: the link is there`).toBe('A')
    expect(
      nav.querySelector('ul[aria-labelledby="nav-host"]'),
      `${what}: no list`,
    ).toBeNull()
    cleanup()
    startAt('#/')
  }
})

test('NL.4: removing the last instance leaves the host link and takes its list away', async () => {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  startAt('#/instances/default')
  let calls = 0
  fakeBff({
    version: VERSION_HOST,
    // 78 GN.1: the nested list is also drawn when the gateway is shown, so this
    // pins the gateway not installed to let the list leave with the last one.
    navGateway: reply(200, NOT_INSTALLED),
    instances: () => {
      calls += 1
      return calls === 1 ? reply(200, [TWO[0]]) : reply(200, [])
    },
  })
  render(<App />)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(0)
  })
  const nav = navEl()
  expect(
    nav?.querySelector('a[href="#/instances/default"]'),
    'listed',
  ).not.toBeNull()
  await act(async () => {
    await vi.advanceTimersByTimeAsync(5_000)
  })
  expect(calls, 'the poll read the list again').toBeGreaterThan(1)
  expect(byId('nav-host')?.tagName, 'the link stays').toBe('A')
  expect(
    navEl()?.querySelector('ul[aria-labelledby="nav-host"]'),
    'the list is gone',
  ).toBeNull()
})

// ── NL.5 Current page ───────────────────────────────────────────────────────

test('NL.5: the host link has aria-current="page" at #/node only, the instance pages keep their own link current', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  const host = () => byId('nav-host')!
  const instance = () =>
    nav.querySelector('a[href="#/instances/default"]') as HTMLElement
  expect(host().hasAttribute('aria-current'), 'not on the Overview').toBe(false)
  navigate('#/instances/default')
  await screen.findByRole('main')
  expect(host().hasAttribute('aria-current'), 'not on an instance page').toBe(
    false,
  )
  expect(instance().getAttribute('aria-current'), 'its own link').toBe('page')
  navigate('#/node')
  await screen.findByRole('heading', { level: 1, name: NODE.name })
  expect(host().getAttribute('aria-current'), 'on the node page').toBe('page')
  expect(instance().hasAttribute('aria-current'), 'not there').toBe(false)
})

// ── NL.6 The page's title ───────────────────────────────────────────────────

test('NL.6: at #/node the h1 and the document title read the host name, and the first line of the copied text is the host name', async () => {
  await open({ version: VERSION_HOST, node: NODE })
  navigate('#/node')
  const h1 = await screen.findByRole('heading', { level: 1, name: NODE.name })
  await arrived(h1 as HTMLElement, en('page-title', NODE.name))
})

test('NL.6: before the host read answers the h1 and the title read "This node", and when it lands both follow, the focus staying on the h1', async () => {
  const h = held()
  startAt('#/node')
  fakeBff({ version: h.answer, node: NODE })
  const view = render(<App />)
  const rerender = () => view.rerender(<App />)
  const before = (await screen.findByRole('heading', {
    level: 1,
    name: en('nav-this-node'),
  })) as HTMLElement
  // React writes the title in a passive effect after the h1 is in the DOM.
  await waitFor(() =>
    expect(document.title, 'the title while the read is open').toBe(
      en('page-title', en('nav-this-node')),
    ),
  )
  // The focus is on the h1 before the name lands (brief 34 NL.6 asks it to
  // stay there, not that the page moves it on a direct load).
  before.focus()
  expect(document.activeElement).toBe(before)
  h.resolve(reply(200, VERSION_HOST))
  const after = (await screen.findByRole('heading', {
    level: 1,
    name: NODE.name,
  })) as HTMLElement
  await waitFor(() =>
    expect(document.title, 'the title follows the name').toBe(
      en('page-title', NODE.name),
    ),
  )
  await settled(rerender, () =>
    expect(document.activeElement, 'the focus stays on the h1').toBe(after),
  )
})

test('NL.6: the name comes from the shell host read, not from GET /api/node, in the loading and the failed states', async () => {
  // The node read still open: the h1 has the host.
  const pending = held()
  startAt('#/node')
  fakeBff({
    version: VERSION_HOST,
    node: pending.answer,
  })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: NODE.name })
  cleanup()
  // The node read failed: the same.
  startAt('#/node')
  fakeBff({
    version: VERSION_HOST,
    node: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: NODE.name })
  cleanup()
  // A reply naming another host: the link and the h1 still read the shell's.
  startAt('#/node')
  fakeBff({
    version: VERSION_HOST,
    node: { ...NODE, name: 'other-node' },
  })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: NODE.name })
  expect(document.querySelector('h1')?.textContent).toBe(NODE.name)
})

// ── NL.7 Keyboard and menu ──────────────────────────────────────────────────

test('NL.7: the Tab order runs Sign out, Overview, the node, its instances, then the Profiles group, Logs and About (amended by 62 GE.2, 71 LG.2)', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  // 78 GN.1: the Gateway entry lands under the node after the nav's read.
  await screen.findByRole('link', { name: en('nav-node-gateway') })
  expect(
    navLinks(nav).map((a) => a.getAttribute('href')),
    'the nav links in the reading order',
  ).toEqual([
    '#/',
    '#/node',
    // Brief 78 (GN.1): the Gateway entry leads the node's nested list.
    '#/settings/gateway',
    '#/instances/default',
    '#/instances/coder',
    '#/profiles/instance',
    '#/profiles/server',
    '#/profiles/model',
    '#/settings/network',
    // Brief 36 (NS3b.1): System follows Network; Gateway left Settings (78 GN.4).
    '#/settings/system',
    // Brief 71 (LG.2): Logs leads the last list, before About.
    '#/logs',
    '#/about',
  ])
  const order = tabbable()
  const at = (el: Element | null) => order.indexOf(el as HTMLElement)
  const signOut = screen.getByRole('button', { name: en('session-sign-out') })
  const overview = nav.querySelector('a[href="#/"]')
  const node = byId('nav-host')
  const gateway = nav.querySelector('a[href="#/settings/gateway"]')
  const instance = nav.querySelector('a[href="#/instances/default"]')
  expect(at(signOut), 'Sign out first').toBeLessThan(at(overview))
  expect(at(overview), 'Overview next').toBeLessThan(at(node))
  expect(at(node), 'the node link leads (34 NL.1)').toBeLessThan(at(gateway))
  expect(
    at(gateway),
    'the Gateway entry before its instances (78 GN.1)',
  ).toBeLessThan(at(instance))
})

test('NL.7: Enter on the node (a click on the link) opens the page and focuses its h1', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  fireEvent.click(await hostLink(nav, NODE.name))
  const h1 = await screen.findByRole('heading', { level: 1, name: NODE.name })
  await arrived(h1 as HTMLElement, en('page-title', NODE.name))
})

test('NL.7: a click on the node link closes the open menu, as any link; Escape is not part of it', async () => {
  const { nav } = await open({ version: VERSION_HOST, instances: TWO })
  fireEvent.click(screen.getByRole('button', { name: en('nav-menu') }))
  expect(nav.classList.contains('open'), 'the menu is open').toBe(true)
  fireEvent.click(await hostLink(nav, NODE.name))
  expect(nav.classList.contains('open'), 'the click closed it').toBe(false)
  // The click moves the hash, and jsdom delivers that hashchange later: wait for
  // the page it opens, so the event does not land on the next test's page.
  await screen.findByRole('heading', { level: 1, name: NODE.name })
})

test('NL.7: the unsaved-changes dialog guards the node link as it guards any link', async () => {
  const dialogs = stubDialog()
  try {
    startAt('#/profiles/server/default')
    fakeBff({ version: VERSION_HOST, instances: TWO })
    render(<App />)
    const main = screen.getByRole('main')
    await within(main).findByRole('heading', {
      level: 3,
      name: en('server-network'),
    })
    const nav = await navOf()
    await hostLink(nav, NODE.name)
    const port = within(main).getByRole('textbox', { name: 'Batch threads' })
    fireEvent.change(port, { target: { value: '17' } })
    fireEvent.click(await hostLink(nav, NODE.name))
    const d = await screen.findByRole('dialog', { name: en('discard-title') })
    expect(d.tagName, 'a native dialog').toBe('DIALOG')
    expect(window.location.hash, 'the address stays on the profile').toBe(
      '#/profiles/server/default',
    )
  } finally {
    dialogs.restore()
  }
})

// ── NL.8 Style ──────────────────────────────────────────────────────────────

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

test('NL.8: no rule of the sheet names the host entry as .nav-label:has(> .icon); .nav-instance keeps its rule, as 37 NW.1 amends it (one line, no overflow-wrap)', () => {
  expect(
    CSS.includes('.nav-label:has('),
    'the rule of 20 N.11 is deleted',
  ).toBe(false)
  const instance = CSS.match(/\.nav-instance\s*\{[^}]*\}/)?.[0] ?? ''
  expect(instance, 'the words of an instance keep their rule').toContain(
    'white-space: nowrap',
  )
  expect(instance, '37 NW.1: no overflow-wrap').not.toContain('overflow-wrap')
})

// ── NL.9 Pointers elsewhere ─────────────────────────────────────────────────

test('NL.9: en_US.json gives the gated-repo link and the hint their new words, and no value names Node info', () => {
  const table = strings as Record<string, string>
  expect(table['hf-repo-account'], 'the second link').toBe(
    "Hugging Face account on this node's page",
  )
  expect(
    table['model-profile-hf-download-hint'],
    'the hint names the page',
  ).toContain("connected on this node's page;")
  expect(
    Object.entries(table).filter(([, text]) => text.includes('Node info')),
    'no English text names Node info',
  ).toEqual([])
})

// ── NL.10 Deleted ───────────────────────────────────────────────────────────

test('NL.10: the keys nav-node and node-title are gone from en_US.json, and the cpu icon is gone from Icon.tsx', () => {
  const table = strings as Record<string, string>
  expect(Object.keys(table)).not.toContain('nav-node')
  expect(Object.keys(table)).not.toContain('node-title')
  const icon = readFileSync(join(import.meta.dirname, 'Icon.tsx'), 'utf8')
  expect(icon, 'no cpu name in the union').not.toContain("| 'cpu'")
  expect(icon, 'no cpu shape').not.toContain('M12 20v2')
  expect(icon, 'the computer icon stays').toContain("| 'computer'")
})

test('NL.10: the source files name no Node info entry (a comment may call the page the node page)', () => {
  for (const file of ['App.tsx', 'About.tsx', 'NodePage.tsx', 'Icon.tsx']) {
    const text = readFileSync(join(import.meta.dirname, file), 'utf8')
    expect(text.includes('Node info'), `${file}: no Node info`).toBe(false)
  }
})

// ── NL.11 and NL.12 The instance's remove texts ─────────────────────────────

test('NL.11: en_US.json gives instance-remove-stop-first the new words', () => {
  const table = strings as Record<string, string>
  expect(table['instance-remove-stop-first']).toBe(
    'To remove this instance, stop it first.',
  )
})

test('NL.12: en_US.json gives instance-remove-question the new words, the name in {0}', () => {
  const table = strings as Record<string, string>
  expect(table['instance-remove-question']).toBe(
    'Remove the instance {0}? Its service, name, address and instance tags are removed; its instance profile stays in the list of instance profiles. This cannot be undone.',
  )
})
