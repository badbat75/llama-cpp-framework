// fe/src/SettingsNetwork36.test.tsx
// Brief 36 (fe/briefs/36-settings.md), slice NS3: the Settings group in the
// nav and the Network page at #/settings/network, read only, from one
// GET /api/settings. "36 NS3.n" is the brief's criterion n. NS3.12 is the
// bff's (Rust) and is not here; the nav-order lists of the other suites, which
// the brief's Ripple names, are amended in their own files.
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
  before,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

const nav = (): HTMLElement =>
  screen.getByRole('navigation', { name: en('nav-label') })

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = HASH) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  const rerender = () => view.rerender(<App />)
  return { bff, main: screen.getByRole('main'), rerender }
}

/** The page once its read landed: the first section heading is there. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await within(r.main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  return r
}

type Section = { h2: HTMLElement; after: Element[] }

/** Each h2 of main with the siblings that follow it up to the next h2. */
function sections(main: HTMLElement): Section[] {
  return Array.from(main.querySelectorAll('h2')).map((h2) => {
    const after: Element[] = []
    for (
      let el = h2.nextElementSibling;
      el !== null && el.tagName !== 'H2';
      el = el.nextElementSibling
    )
      after.push(el)
    return { h2: h2 as HTMLElement, after }
  })
}

const sectionOf = (main: HTMLElement, title: string): Section => {
  const s = sections(main).find((x) => x.h2.textContent?.trim() === title)
  if (!s) throw new Error(`no section ${title}`)
  return s
}

const dlOf = (s: Section): HTMLElement | undefined =>
  s.after.find((e) => e.tagName === 'DL') as HTMLElement | undefined

/** The fieldset a section holds in place of its list (55 NS4c.2). */
const fieldIn = (main: HTMLElement, title: string): HTMLElement | undefined =>
  sectionOf(main, title).after.find((e) => e.tagName === 'FIELDSET') as
    HTMLElement | undefined

const WEB = () => en('settings-web-title')
const GATEWAY = () => en('settings-gateway-title')
const INSTANCES = () => en('settings-instances-title')

// ── NS3.1, NS3.2: the nav ───────────────────────────────────────────────

test('36 NS3.1: signed in, p#nav-settings.nav-label reads Settings, no icon, then ul labelled by it whose first li is the Network link to #/settings/network with the network icon first; both after the Profiles list and before About', async () => {
  await open({}, '#/')
  const n = nav()
  const label = n.querySelector('p#nav-settings')
  expect(label, 'the group label').not.toBeNull()
  expect(label!.classList.contains('nav-label'), 'a .nav-label').toBe(true)
  expect(label!.textContent?.trim(), 'reading nav-settings').toBe(
    en('nav-settings'),
  )
  expect(label!.querySelector('svg'), 'no icon on the label').toBeNull()
  const list = n.querySelector('ul[aria-labelledby="nav-settings"]')
  expect(list, 'the list is labelled by the label').not.toBeNull()
  // 36 NS3b.1 replaces NS3.1's "one li": the list now holds three, Network
  // first (the whole list is pinned in SettingsSystemGateway36b.test.tsx).
  const first = list!.firstElementChild
  expect(first?.tagName, 'an li first').toBe('LI')
  const link = first!.querySelector('a')!
  expect(link.getAttribute('href')).toBe(HASH)
  const icon = link.firstElementChild
  expect(icon?.tagName.toLowerCase(), 'the icon first').toBe('svg')
  expect(icon?.classList.contains('icon')).toBe(true)
  expect(icon?.getAttribute('aria-hidden')).toBe('true')
  expect(link.textContent?.trim(), 'the words').toBe(en('nav-settings-network'))
  expect(
    within(n).getByRole('link', { name: en('nav-settings-network') }),
    'accessible name Network',
  ).toBe(link)
  const profiles = n.querySelector('ul[aria-labelledby="nav-profiles"]')!
  const about = n.querySelector('a[href="#/about"]')!.closest('ul')!
  expect(
    profiles.compareDocumentPosition(label!) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after the Profiles list',
  ).toBeTruthy()
  expect(
    list!.compareDocumentPosition(about) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before the About list',
  ).toBeTruthy()
})

test('36 NS3.1: signed out there is no nav', async () => {
  fakeBff({ session: 'signed-out' })
  render(<App />)
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(document.querySelector('nav')).toBeNull()
})

test('36 NS3.2: the Network link has aria-current="page" at #/settings/network, no other nav link has any, and on other routes it has none', async () => {
  await open()
  const link = () =>
    within(nav()).getByRole('link', { name: en('nav-settings-network') })
  await waitFor(() => expect(link().getAttribute('aria-current')).toBe('page'))
  const others = Array.from(nav().querySelectorAll('a')).filter(
    (a) => a !== link(),
  )
  expect(
    others.filter((a) => a.hasAttribute('aria-current')).map((a) => a.hash),
    'no other link carries aria-current',
  ).toEqual([])
  for (const hash of ['#/about', '#/profiles/model', '#/']) {
    navigate(hash)
    await waitFor(() =>
      expect(link().hasAttribute('aria-current'), hash).toBe(false),
    )
  }
})

// ── NS3.3: the route ────────────────────────────────────────────────────

test.each(['#/settings', '#/settings/', '#/settings/other'])(
  '36 NS3.3: %s is the not-found page and sends no request to /api/settings',
  async (hash) => {
    const { bff, main } = await open({}, hash)
    expect(await within(main).findByText(en('not-found'))).toBeTruthy()
    await quiet(bff)
    expect(bff.to('GET', GET), 'nothing asked').toHaveLength(0)
    expect(
      within(main).queryByRole('heading', {
        level: 1,
        name: en('settings-network-title'),
      }),
      'not the Network page',
    ).toBeNull()
  },
)

test('36 NS3.3: on arrival the h1 reads Network, the title is the page-title filled with it and the focus is on the h1', async () => {
  const { main } = await open()
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: en('settings-network-title'),
  })
  await arrived(h1, en('page-title', en('settings-network-title')))
})

test('36 NS3.3: a click on the Network link closes the open menu', async () => {
  await open({}, '#/about')
  const button = screen.getByRole('button', { name: en('nav-menu') })
  fireEvent.click(button)
  expect(button.getAttribute('aria-expanded'), 'open').toBe('true')
  fireEvent.click(
    within(nav()).getByRole('link', { name: en('nav-settings-network') }),
  )
  await waitFor(() =>
    expect(button.getAttribute('aria-expanded'), 'closed').toBe('false'),
  )
})

// ── NS3.4: one read ─────────────────────────────────────────────────────

test('36 NS3.4: each arrival sends exactly one GET /api/settings and nothing else of the page; staying sends no more; coming back sends one more (amended by 62 GE.1)', async () => {
  const { bff, main } = await loaded()
  await quiet(bff)
  expect(bff.to('GET', GET), 'one read').toHaveLength(1)
  const pageCalls = bff.calls.filter(
    (c) =>
      c.path.startsWith('/api/') &&
      !/^\/api\/(session|version|node|instances|profiles\/names)/.test(c.path),
  )
  // 62 GE.1: the nav's one read of the gateway is one of the session's fetches;
  // the order of the two is not pinned.
  expect(
    pageCalls.map((c) => `${c.method} ${c.path}`).sort(),
    'the page sends nothing else but the nav read of the gateway',
  ).toEqual([`GET ${GET}`, 'GET /api/gateway/enabled'].sort())
  navigate('#/about')
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 1,
    name: en('about-title'),
  })
  navigate(HASH)
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  await quiet(bff)
  expect(bff.to('GET', GET), 'one per arrival').toHaveLength(2)
  void main
})

// ── NS3.5: loading ──────────────────────────────────────────────────────

test('36 NS3.5: while the read is open the h1 and the hidden status settings-loading are there at once, the skeleton of three lines only after 300 ms, and no h2', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const h = held()
  const { main } = await open({ settings: h.answer })
  expect(
    await within(main).findByRole('heading', {
      level: 1,
      name: en('settings-network-title'),
    }),
  ).toBeTruthy()
  const status = await within(main).findByRole('status')
  expect(status.textContent?.trim()).toBe(en('settings-loading'))
  expect(
    status.classList.contains('visually-hidden'),
    'not shown, only read',
  ).toBe(true)
  expect(main.querySelectorAll('.skeleton').length, 'no skeleton yet').toBe(0)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(300)
  })
  const lines = main.querySelectorAll('.skeleton')
  expect(lines.length, 'three lines').toBe(3)
  expect(
    lines[0]!.parentElement!.getAttribute('aria-hidden'),
    'hidden from assistive technology',
  ).toBe('true')
  expect(main.querySelectorAll('h2').length, 'no h2 yet').toBe(0)
  h.resolve(reply(200, SETTINGS))
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
})

// ── NS3.6: loaded ───────────────────────────────────────────────────────

test('36 NS3.6: three sections in order, each an h2, a p.intro, then a field (no list): Web UI Address, Gateway Address, Instances Port range; the other settings are not shown', async () => {
  const { main } = await loaded()
  const all = sections(main)
  expect(
    all.map((s) => s.h2.textContent?.trim()),
    'the h2s, in order',
  ).toEqual([WEB(), GATEWAY(), INSTANCES()])
  const expected: Array<[string, string]> = [
    [en('settings-web-intro'), en('settings-address')],
    [en('settings-gateway-intro'), en('settings-address')],
    [en('settings-instances-intro'), en('settings-port-range')],
  ]
  all.forEach((s, i) => {
    const intro = s.after[0]!
    expect(intro.tagName, `section ${i}: a paragraph first`).toBe('P')
    expect(intro.classList.contains('intro'), 'a p.intro').toBe(true)
    expect(intro.textContent?.trim(), 'its intro').toBe(expected[i]![0])
    // 57 NS5d: the Web UI's setting is a field too (55 NS4c.2): no list.
    expect(dlOf(s), 'no list: a field instead').toBeUndefined()
    expect(s.after[1]!.tagName, 'then the field').toBe('FIELDSET')
  })
  const text = main.textContent ?? ''
  for (const hidden of [
    SETTINGS.settings['node.models-dir']!.effective!,
    'inactive',
  ])
    expect(text, `${hidden} is not shown in NS3`).not.toContain(hidden)
  expect(
    Array.from(main.querySelectorAll('dd')).map((dd) => dd.textContent),
    'the gateway source is not shown in NS3',
  ).not.toContain('manager')
  expect(
    main.contains(document.activeElement) &&
      document.activeElement !== main.querySelector('h1') &&
      document.activeElement !== main,
    'nothing but the h1 holds the focus',
  ).toBe(false)
})

// ── NS3.7: a value ──────────────────────────────────────────────────────

test('36 NS3.7: the Web UI field shows a file value in .mono with no (default) mark, and the range is a ticked field with no mark', async () => {
  const { main } = await loaded()
  // 57 NS5d: the Web UI's value is its field's input (55 NS4c.2), not a dd.
  const web = fieldIn(main, WEB())!
  const input = within(web).getByRole('textbox', {
    name: en('settings-address'),
  }) as HTMLInputElement
  expect(input.value, 'a file value as sent').toBe('0.0.0.0:23601')
  expect(input.classList.contains('mono'), 'in .mono').toBe(true)
  expect(
    web.querySelector('span.muted'),
    'no (default) on a file value',
  ).toBeNull()
  // 55 NS4c.2: the range's box says default now; no muted mark beside a value.
  const range = fieldIn(main, INSTANCES())!
  expect(range.querySelector('span.muted'), 'no (default) mark').toBeNull()
  expect(
    (
      within(range).getByRole('checkbox', {
        name: en('field-default'),
      }) as HTMLInputElement
    ).checked,
    'the box is ticked: the value is the default',
  ).toBe(true)
})

test('36 NS3.7: effective null in the Web UI still shows the value as sent in its field, never a blank one', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'web.listen': {
        value: 'bogus',
        effective: null,
        reason: { key: 'node-listen-invalid', args: ['bogus'] },
      },
    }),
  })
  // 57 NS5d: the value is the field's input (55 NS4c.2), as sent.
  const input = within(fieldIn(main, WEB())!).getByRole('textbox', {
    name: en('settings-address'),
  }) as HTMLInputElement
  expect(input.value, 'the value as sent').toBe('bogus')
})

// ── NS3.8: the loopback note ────────────────────────────────────────────

// 66a (brief 66 2.1, BC.4): the Gateway section takes the Bind choice, so the
// note is the reach line of localhost alone; the three loopback literals of
// 36 NS3.8 are one choice now, and the other choices show none.
test.each([
  ['localhost', true],
  ['localhost, eno1', false],
  ['all', false],
  ['eno1', false],
])(
  '36 NS3.8 (66a BC.4): a Gateway bind of %s shows the loopback note: %s',
  async (bind, note) => {
    const { main } = await loaded({
      settings: settingsWith({
        'gateway.listen': {
          bind,
          port: 23600,
          value: null,
          effective: null,
          revision: 'r1',
        },
      }),
    })
    // 55 NS4c.2: the Gateway's note sits in its fieldset, after the choice.
    const field = fieldIn(main, GATEWAY())!
    const notes = Array.from(field.querySelectorAll('*')).filter(
      (el) =>
        el.children.length === 0 &&
        el.textContent?.trim() === en('instance-address-local'),
    )
    expect(notes, note ? 'the note in the field' : 'no note').toHaveLength(
      note ? 1 : 0,
    )
  },
)

test('36 NS3.8: the note follows the section whose address is loopback, not the others', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'web.listen': { value: '127.0.0.1:23601', effective: '127.0.0.1:23601' },
    }),
  })
  expect(
    sectionOf(main, WEB()).after.some((e) =>
      e.textContent?.includes(en('instance-address-local')),
    ),
    'the Web UI section',
  ).toBe(true)
  expect(
    sectionOf(main, GATEWAY()).after.some((e) =>
      e.textContent?.includes(en('instance-address-local')),
    ),
    'not the Gateway section',
  ).toBe(false)
  expect(
    main.textContent?.split(en('instance-address-local')).length,
    'once',
  ).toBe(2)
})

// ── 64 LO.7: the note while the section is dirty ────────────────────────

// The Web UI section keeps its literal field until 66b (brief 66 section 4).
test.each([
  ['the Web UI', WEB, 'web.listen', '0.0.0.0:23601', '127.0.0.1:23601'],
])(
  '64 LO.7: in %s section, typing a different address removes the loopback note at once, and typing the saved one back shows it again',
  async (_name, title, id, typed, saved) => {
    const { main } = await loaded({
      settings: settingsWith({ [id]: { value: saved, effective: saved } }),
    })
    const field = fieldIn(main, title())!
    const input = within(field).getByRole('textbox', {
      name: en('settings-address'),
    })
    expect(
      within(field).queryByText(en('instance-address-local')),
      'clean: the note shows',
    ).not.toBeNull()
    fireEvent.change(input, { target: { value: typed } })
    expect(
      within(field).queryByText(en('instance-address-local')),
      'dirty: no note',
    ).toBeNull()
    fireEvent.change(input, { target: { value: saved } })
    expect(
      within(field).queryByText(en('instance-address-local')),
      'typed back: the note shows',
    ).not.toBeNull()
  },
)

// 66a (brief 66 2.1 and 2.2, decision 2, which narrows 64 LO.7): the reach
// line follows the selection live, while dirty too, and is not a saved-value
// note any more.
test('66a BC.4 (64 LO.7 narrowed): in the Gateway section the reach line follows the choice at once, while dirty: localhost alone shows the note, All and an interface show the network line, and localhost alone again shows the note', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        value: null,
        effective: null,
        revision: 'r1',
      },
    }),
  })
  const field = fieldIn(main, GATEWAY())!
  expect(
    within(field).queryByText(en('instance-address-local')),
    'clean: the note shows',
  ).not.toBeNull()
  fireEvent.click(within(field).getByRole('radio', { name: en('bind-all') }))
  expect(
    within(field).queryByText(en('instance-address-local')),
    'All: no localhost note',
  ).toBeNull()
  expect(
    within(field).queryByText(en('bind-reach-network')),
    'All: the network line',
  ).not.toBeNull()
  fireEvent.click(within(field).getByRole('radio', { name: en('bind-some') }))
  expect(
    within(field).queryByText(en('instance-address-local')),
    'localhost alone again: the note',
  ).not.toBeNull()
})

// ── NS3.9: a refused value ──────────────────────────────────────────────

test('36 NS3.9: a refused range shows Unknown and a Notice after the dl with the changed api-engine-ports-invalid text, a triangle-alert icon, no role', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'node.engine-ports': {
        value: '23700-23620',
        effective: null,
        reason: { key: 'engine-ports-invalid', args: ['23700-23620'] },
      },
    }),
  })
  // 55 NS4c.2: the range is a field; its notice sits in the fieldset.
  const notice = fieldIn(main, INSTANCES())!.querySelector(
    '.notice',
  ) as HTMLElement
  expect(notice, 'a .notice in the field').not.toBeNull()
  expect(notice.getAttribute('role'), 'no alert: nobody acted').toBeNull()
  expect(notice.textContent?.trim()).toBe(
    en('api-engine-ports-invalid', '23700-23620'),
  )
  expect(notice.textContent).toContain('so the node cannot pick a port')
  expect(notice.textContent).not.toContain('then create again')
  const icon = notice.querySelector('svg.icon')
  expect(icon, 'the icon').not.toBeNull()
  expect(icon!.getAttribute('aria-hidden')).toBe('true')
  expect(
    notice.querySelector('[role]'),
    'nothing inside is an alert either',
  ).toBeNull()
  expect(
    main.querySelectorAll('.notice').length,
    'only the refused setting has one',
  ).toBe(1)
})

test('36 NS3.9: web.listen with node-file-unreadable [bff.ini] shows its notice in the Web UI field', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'web.listen': {
        value: null,
        effective: null,
        reason: { key: 'node-file-unreadable', args: ['bff.ini'] },
      },
    }),
  })
  // 57 NS5d: the file's refusal sits in the Web UI's field, after its notes.
  const notice = fieldIn(main, WEB())!.querySelector('.notice') as HTMLElement
  expect(notice, 'a .notice in the Web UI field').not.toBeNull()
  expect(notice.textContent?.trim()).toBe(
    en('api-node-file-unreadable', 'bff.ini'),
  )
})

test('36 NS3.9: the notice follows the loopback note when both show; node-listen-invalid fills {0} by position', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'gateway.listen': {
        bind: 'localhost',
        port: 80,
        value: null,
        effective: null,
        revision: 'r1',
        reason: { key: 'node-listen-invalid', args: ['127.0.0.1:80'] },
      },
    }),
  })
  // 55 NS4c.2 and 66a BC.4: in the Gateway's field, the reach line first, then
  // the notice.
  const field = fieldIn(main, GATEWAY())!
  const note = within(field).getByText(en('instance-address-local'))
  const notice = field.querySelector('.notice') as HTMLElement
  expect(notice, 'then the notice, in the field').not.toBeNull()
  expect(before(note, notice), 'the note first').toBe(true)
  expect(notice.textContent?.trim()).toBe(
    en('api-node-listen-invalid', '127.0.0.1:80'),
  )
})

test('36 NS3.9: a reason key the page does not know shows api-other filled with the key', async () => {
  const { main } = await loaded({
    settings: settingsWith({
      'web.listen': {
        reason: { key: 'something-new', args: ['x'] },
      },
    }),
  })
  // 57 NS5d: the Web UI's notice sits in its field, after its notes.
  const notice = fieldIn(main, WEB())!.querySelector('.notice') as HTMLElement
  expect(notice, 'a .notice in the Web UI field').not.toBeNull()
  expect(notice.textContent?.trim()).toBe(en('api-other', 'something-new'))
})

// ── NS3.10: the gateway is not installed ────────────────────────────────

// 36 NS3.10 is replaced by 62 GE.7 (SettingsGatewayMenu62.test.tsx).

// ── NS3.11: a failed read ───────────────────────────────────────────────

test('36 NS3.11: a 401 shows the sign-in page in place', async () => {
  const { main } = await open({
    settings: () => reply(401, { key: 'session-required', args: [] }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('signin-title'),
  })
})

test('36 NS3.11: a 503 client-unavailable shows api-client-unavailable under the h1 with a secondary Read again button, and no alert', async () => {
  const { main } = await open({
    settings: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  const msg = await within(main).findByText(en('api-client-unavailable'))
  expect(msg.getAttribute('role'), 'no alert: a load').toBeNull()
  expect(main.querySelector('[role="alert"]')).toBeNull()
  const button = within(main).getByRole('button', { name: en('read-again') })
  expect(button.classList.contains('secondary'), 'a secondary button').toBe(
    true,
  )
  expect(main.querySelectorAll('h2').length, 'no sections').toBe(0)
  const h1 = within(main).getByRole('heading', { level: 1 })
  expect(
    h1.compareDocumentPosition(msg) & Node.DOCUMENT_POSITION_FOLLOWING,
    'under the h1',
  ).toBeTruthy()
})

const BAD: Array<[string, BffOptions['settings']]> = [
  [
    'a 500 with another key',
    () => reply(500, { key: 'client-other', args: [] }),
  ],
  ['a 502', () => reply(502, { key: 'client-other', args: [] })],
  ['a 404', () => reply(404, 'Not Found')],
  ['a 200 that is not JSON', () => reply(200, 'oops')],
  [
    'a settings object lacking web.listen',
    (() => {
      const { 'web.listen': _w, ...rest } = SETTINGS.settings
      void _w
      return () => reply(200, { ...SETTINGS, settings: rest })
    })(),
  ],
  [
    'a settings object lacking gateway.listen',
    (() => {
      const { 'gateway.listen': _g, ...rest } = SETTINGS.settings
      void _g
      return () => reply(200, { ...SETTINGS, settings: rest })
    })(),
  ],
  [
    'a settings object lacking node.engine-ports',
    (() => {
      const { 'node.engine-ports': _e, ...rest } = SETTINGS.settings
      void _e
      return () => reply(200, { ...SETTINGS, settings: rest })
    })(),
  ],
  [
    'a value that is a number',
    () => reply(200, settingsWith({ 'web.listen': { effective: 5 as never } })),
  ],
  [
    'a value that is an object',
    () =>
      reply(200, settingsWith({ 'node.engine-ports': { value: {} as never } })),
  ],
  ['a network failure', () => Promise.reject(new TypeError('Failed to fetch'))],
]

test.each(BAD)(
  '36 NS3.11: %s shows settings-failed (no alert) and Read again',
  async (_name, settings) => {
    const { main } = await open({ settings })
    const msg = await within(main).findByText(en('settings-failed'))
    expect(msg.getAttribute('role'), 'no alert: a load').toBeNull()
    expect(main.querySelector('[role="alert"]')).toBeNull()
    expect(
      within(main).getByRole('button', { name: en('read-again') }),
    ).toBeTruthy()
    expect(main.querySelectorAll('h2').length, 'no sections').toBe(0)
  },
)

test('36 NS3.11: a read that is not answered within 15 s shows settings-failed and Read again', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const h = held()
  const { main } = await open({ settings: h.answer })
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15_000)
  })
  expect(await within(main).findByText(en('settings-failed'))).toBeTruthy()
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('36 NS3.11: Read again sends one new GET, a second click while it is open sends nothing, the loading state shows, and on success the focus is on the h1', async () => {
  let n = 0
  const second = held()
  const { bff, main, rerender } = await open({
    settings: (init) => {
      n += 1
      if (n === 1) return reply(503, { key: 'client-unavailable', args: [] })
      return second.answer(init)
    },
  })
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
  expect(main.querySelectorAll('h2').length, 'no sections while open').toBe(0)
  second.resolve(reply(200, SETTINGS))
  const h1 = within(main).getByRole('heading', { level: 1 })
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  await settled(rerender, () =>
    expect(document.activeElement, 'the focus is on the h1').toBe(h1),
  )
})

test('36 NS3.11: a new failure after Read again leaves the focus on the button', async () => {
  let n = 0
  const { bff, main, rerender } = await open({
    settings: () => {
      n += 1
      return n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(500, { key: 'client-other', args: [] })
    },
  })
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
    expect(document.activeElement, 'the focus stays on the button').toBe(again),
  )
})
