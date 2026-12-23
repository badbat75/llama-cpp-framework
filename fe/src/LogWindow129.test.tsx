// fe/briefs/129-log-window.md, slice W1 (LW129.1 to .16): the links that open
// a log in a window of its own, and that window. "LW129.n" is the brief's
// criterion n. .9 is brief 71's LG.3 (LogScreen71a.test.tsx). jsdom draws no
// boxes and applies no sheet: the layout of .11, .12, .14 and .16 is pinned as
// the sheet's text, its geometry is the UX check's.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { declOf, parts, rulesOf } from './test/css.ts'
import {
  SETTINGS,
  en,
  held,
  quiet,
  reply,
  settingsWith,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { linesEvent } from './test/stream.ts'
import {
  alertText,
  box,
  filterField,
  main,
  push,
  refuse,
  status,
  type,
  wire,
  type Answer,
} from './test/logWindow.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  startAt('')
})

const settings: BffOptions = { settings: SETTINGS }

/** The app signed in at `hash`. */
async function open(hash: string, w: Parameters<typeof wire>[0] = {}) {
  startAt(hash)
  const ctx = wire(w)
  render(<App />)
  await waitFor(() => expect(main().querySelector('h1')).not.toBeNull())
  return ctx
}

async function opened(hash: string, w: Parameters<typeof wire>[0] = {}) {
  const ctx = await open(hash, w)
  await waitFor(() => expect(box()).not.toBeNull())
  return ctx
}

const logLink = (words = en('instance-show-log'), scope = main()) =>
  within(scope).findByRole('link', {
    name: new RegExp(
      `^${words}\\s*${en('logs-opens-window').replace(/[()]/g, '\\$&')}$`,
    ),
  })

/** LW129.1: the one shape every link to a log has. */
function expectWindowLink(a: HTMLElement, log: string) {
  expect(a.getAttribute('href')).toBe(`#/logs/${log}`)
  expect(a.getAttribute('target')).toBe(
    `private-ai-log-${log.replace(/\//g, '-')}`,
  )
  expect(a.getAttribute('rel'), 'noopener would open a new window').toBeNull()
  const icons = a.querySelectorAll('svg[aria-hidden="true"]')
  expect(icons, 'scroll-text, then external-link').toHaveLength(2)
  const hidden = a.querySelector('.visually-hidden')!
  expect(hidden.textContent?.trim()).toBe(en('logs-opens-window'))
  const follows = (x: Node, y: Node) =>
    (x.compareDocumentPosition(y) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
  expect(follows(icons[0]!, hidden)).toBe(true)
}

const handle = () => ({ focus: vi.fn() })
const stubOpen = (result: unknown) =>
  vi.spyOn(window, 'open').mockReturnValue(result as Window | null)

// ── The links (.1, .5, .6, .7) ──────────────────────────────────────────

test('LW129.1, .5: the instance page link is named "Show log (opens in a new window)", with its target, no rel and the two icons', async () => {
  await open('#/instances/coder')
  const a = await logLink()
  expectWindowLink(a, 'instance/coder')
  expect(a.classList.contains('instance-show-log')).toBe(true)
})

test('LW129.6: Settings > Gateway has the gateway log link last in the Switch row', async () => {
  await open('#/settings/gateway', { options: settings })
  const a = await logLink()
  expectWindowLink(a, 'gateway')
  expect(main().querySelector('.gateway-switch')!.lastElementChild).toBe(a)
})

test('LW129.6: no gateway log link when the gateway is not installed', async () => {
  const body = settingsWith(
    {},
    { gateway: { installed: false, enabled: false, state: 'inactive' } },
  )
  await open('#/settings/gateway', {
    options: { settings: () => reply(200, body) },
  })
  await within(main()).findByText(en('settings-gateway-not-installed'))
  expect(main().querySelector('a[href="#/logs/gateway"]')).toBeNull()
})

test('LW129.6: no gateway log link while the page loads, one under the failure when its read failed', async () => {
  const h = held()
  await open('#/settings/gateway', { options: { settings: h.answer } })
  await within(main()).findByText(en('settings-loading'))
  expect(main().querySelector('a[href="#/logs/gateway"]')).toBeNull()
  h.resolve(reply(500, { key: 'other', args: [] }))
  const again = await within(main()).findByRole('button', {
    name: en('read-again'),
  })
  const a = await logLink()
  expectWindowLink(a, 'gateway')
  expect(
    again.compareDocumentPosition(a) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(a.closest('p')?.textContent ?? '').not.toContain(en('settings-failed'))
})

/** The Logs section of Settings > System, and its two links. */
async function logsSection() {
  const h2 = await within(main()).findByRole('heading', {
    level: 2,
    name: en('settings-logs-title'),
  })
  const section = h2.closest('section')!
  expect(section, 'a section').not.toBeNull()
  expect(section.querySelector('p.intro')?.textContent).toBe(en('logs-intro'))
  const items = section.querySelectorAll('ul > li > a')
  expect(items).toHaveLength(2)
  expectWindowLink(
    await logLink(en('settings-logs-manager'), section),
    'manager',
  )
  expectWindowLink(await logLink(en('settings-logs-web'), section), 'web')
  return section
}

test('LW129.7: Settings > System has the Logs section after the models folder, with the manager and web service links', async () => {
  await open('#/settings/system', { options: settings })
  const folder = await waitFor(() => {
    const el = document.getElementById('settings-models-dir-grant-status')
    const heading = within(main()).getByRole('heading', {
      level: 2,
      name: en('settings-models-dir-title'),
    })
    return el ?? heading
  })
  const section = await logsSection()
  expect(
    folder.compareDocumentPosition(section) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('LW129.7: the Logs section does not wait for the page read, and stays when it fails', async () => {
  const h = held()
  await open('#/settings/system', { options: { settings: h.answer } })
  await within(main()).findByText(en('settings-loading'))
  await logsSection()
  h.resolve(reply(500, { key: 'other', args: [] }))
  await within(main()).findByText(en('settings-failed'))
  await logsSection()
})

// ── The click (.2, .3, .4) ──────────────────────────────────────────────

test('LW129.2, .3: a plain click opens the popup under the link target and focuses it; a second click reuses the name', async () => {
  await open('#/instances/coder')
  const a = await logLink()
  const win = handle()
  const spy = stubOpen(win)
  expect(fireEvent.click(a), 'default prevented').toBe(false)
  expect(fireEvent.click(a)).toBe(false)
  expect(spy.mock.calls).toHaveLength(2)
  for (const [href, target, features] of spy.mock.calls) {
    expect(String(href)).toMatch(/#\/logs\/instance\/coder$/)
    expect(target).toBe('private-ai-log-instance-coder')
    expect(features).toBe('popup,width=960,height=640')
  }
  expect(win.focus).toHaveBeenCalledTimes(2)
  expect(window.location.hash).toBe('#/instances/coder')
})

test('LW129.2: a blocked popup (null) leaves the click to the browser', async () => {
  await open('#/instances/coder')
  const a = await logLink()
  const spy = stubOpen(null)
  expect(fireEvent.click(a), 'not prevented').toBe(true)
  expect(spy).toHaveBeenCalledOnce()
})

test.each([
  ['Ctrl', { ctrlKey: true }],
  ['Shift', { shiftKey: true }],
  ['Alt', { altKey: true }],
  ['Meta', { metaKey: true }],
  ['the middle button', { button: 1 }],
])(
  "LW129.2: a click with %s is the browser's: no window.open, not prevented",
  async (_name, init) => {
    await open('#/instances/coder')
    const a = await logLink()
    const spy = stubOpen(handle())
    expect(fireEvent.click(a, init)).toBe(true)
    expect(spy).not.toHaveBeenCalled()
  },
)

test('LW129.4: with unsaved edits the link opens the window: no Discard dialog, the edit and the address stay', async () => {
  await open('#/settings/system', { options: settings })
  const field = await within(main()).findByLabelText(en('settings-folder'), {
    selector: 'input',
  })
  if ((field as HTMLInputElement).disabled) {
    fireEvent.click(within(main()).getByRole('checkbox'))
  }
  fireEvent.change(field, { target: { value: '/srv/unsaved' } })
  const spy = stubOpen(handle())
  fireEvent.click(await logLink(en('settings-logs-manager')))
  expect(spy).toHaveBeenCalledOnce()
  expect(screen.queryByRole('dialog')).toBeNull()
  expect((field as HTMLInputElement).value).toBe('/srv/unsaved')
  expect(window.location.hash).toBe('#/settings/system')
})

// ── The window (.8, .10) ────────────────────────────────────────────────

test.each([
  ['manager', ['/api/session', '/api/logs/manager']],
  [
    'instance/coder',
    ['/api/session', '/api/instances', '/api/logs/instance/coder'],
  ],
])(
  'LW129.8: #/logs/%s is one main with the log and nothing else, and reads only what it shows',
  async (log, reads) => {
    const { bff, seen } = await opened(`#/logs/${log}`)
    await quiet(bff)
    expect(screen.getAllByRole('main')).toHaveLength(1)
    for (const role of ['banner', 'navigation', 'contentinfo'])
      expect(screen.queryByRole(role), role).toBeNull()
    for (const sel of ['.skip-link', '.menu-button', '.session', '.banner'])
      expect(document.querySelector(sel), sel).toBeNull()
    const asked = new Set(seen.map((p) => p.replace(/\/stream$/, '')))
    expect([...asked].sort()).toEqual([...reads].sort())
  },
)

test('LW129.10: #/logs is rewritten in place to #/ and the Overview shows', async () => {
  const before = window.history.length
  const { tailReads } = await open('#/logs')
  await waitFor(() => expect(window.location.hash).toBe('#/'))
  expect(window.history.length).toBe(before)
  expect(
    await screen.findByRole('navigation', { name: en('nav-label') }),
  ).toBeTruthy()
  expect(tailReads).toEqual([])
})

/** The unknown log's Message and its way home. */
function expectUnknown() {
  expect(within(main()).getByText(en('api-log-unknown'))).toBeTruthy()
  const home = within(main()).getByRole('link', { name: en('not-found-home') })
  expect(home.getAttribute('href')).toBe('#/')
}

test('LW129.10: an address that is no log has its own h1, the Message and the way home, and asks no log', async () => {
  const { bff, seen } = await open('#/logs/nonsense')
  expect(within(main()).getByRole('heading', { level: 1 }).textContent).toBe(
    en('logs-window-unknown'),
  )
  expectUnknown()
  await quiet(bff)
  expect(seen.filter((p) => p.startsWith('/api/logs/'))).toEqual([])
})

test('LW129.10: a 404 log-unknown tail shows the Message and the way home under the log h1', async () => {
  await open('#/logs/manager', { tails: [refuse(404, 'log-unknown')] })
  await within(main()).findByText(en('api-log-unknown'))
  expect(within(main()).getByRole('heading', { level: 1 }).textContent).toBe(
    en('logs-title', en('logs-name-manager')),
  )
  expectUnknown()
})

// ── The bar (.11, .12) ──────────────────────────────────────────────────

test('LW129.11: div.logs-bar is first in main: h1, filter, count, Follow, Download in DOM order', async () => {
  await opened('#/logs/manager')
  type('a')
  const bar = main().firstElementChild as HTMLElement
  expect(bar.matches('div.logs-bar')).toBe(true)
  const order = [
    within(bar).getByRole('heading', { level: 1 }),
    within(bar).getByRole('searchbox'),
    bar.querySelector('.logs-count')!,
    within(bar).getByRole('switch', { name: en('logs-follow') }),
    within(bar).getByRole('button', { name: en('logs-download') }),
  ]
  for (let i = 1; i < order.length; i++)
    expect(
      order[i - 1]!.compareDocumentPosition(order[i]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `item ${i} after item ${i - 1}`,
    ).toBeTruthy()
})

test('LW129.11, .16: a refused tail leaves the h1 alone in the bar', async () => {
  await open('#/logs/manager', { tails: [refuse(503, 'log-unavailable')] })
  await within(main()).findByText(en('api-log-unavailable'))
  const bar = main().querySelector('.logs-bar')!
  expect(Array.from(bar.children).map((c) => c.tagName)).toEqual(['H1'])
})

test('LW129.12: the h1 carries its whole name as its title', async () => {
  const long = 'x'.repeat(64)
  await opened('#/logs/instance/ab12cd34', {
    options: {
      instances: [
        { id: 'ab12cd34', engine: 'llama.cpp', state: 'active', label: long },
      ],
    },
  })
  await waitFor(() =>
    expect(
      within(main()).getByRole('heading', { level: 1 }).getAttribute('title'),
    ).toBe(en('logs-title', long)),
  )
})

// ── The filter and Download (.13, .14) ──────────────────────────────────

test('LW129.13: no hint; while the field holds text an x button named logs-filter-clear and an aria-hidden count', async () => {
  await opened('#/logs/manager')
  expect(filterField().getAttribute('aria-describedby')).toBeNull()
  expect(document.querySelector('.logs-filter-hint')).toBeNull()
  expect(document.querySelector('.logs-count')).toBeNull()
  expect(
    within(main()).queryByRole('button', { name: en('logs-filter-clear') }),
  ).toBeNull()
  type('alp')
  const clear = within(main()).getByRole('button', {
    name: en('logs-filter-clear'),
  })
  expect(clear.querySelector('svg')).not.toBeNull()
  expect(clear.textContent, 'an icon button, no words shown').toSatisfy(
    (s: string) =>
      s.trim() === '' || clear.querySelector('.visually-hidden') !== null,
  )
  const count = document.querySelector('.logs-count')!
  expect(count.textContent).toBe(en('logs-count', '1', '2'))
  expect(count.getAttribute('aria-hidden')).toBe('true')
})

test('LW129.13: the count stays true as lines arrive, the hidden status speaks on typing only', async () => {
  const { streams } = await opened('#/logs/manager')
  await waitFor(() => expect(streams).toHaveLength(1))
  type('alp')
  const said = en('logs-filter-count', '1', '2')
  await waitFor(() => expect(status()).toBe(said))
  await push(streams[0]!, linesEvent('c2', [{ time: null, text: 'alpine' }]))
  await waitFor(() =>
    expect(document.querySelector('.logs-count')!.textContent).toBe(
      en('logs-count', '2', '3'),
    ),
  )
  expect(status()).toBe(said)
})

test('LW129.14: while filtering, Download has the tip and is described by it; no note line', async () => {
  await opened('#/logs/manager')
  const download = () =>
    within(main()).getByRole('button', { name: en('logs-download') })
  expect(download().getAttribute('aria-describedby')).toBeNull()
  type('alp')
  const id = download().getAttribute('aria-describedby')!
  const tip = document.getElementById(id)!
  expect(tip.textContent).toBe(en('logs-download-filter-note'))
  expect(tip.classList.contains('hint-tip')).toBe(true)
  expect(document.querySelector('.logs-download-note')).toBeNull()
})

// ── Messages (.15) ──────────────────────────────────────────────────────

test('LW129.15: under the bar, always there and empty: the hidden status, the strip and the alert', async () => {
  await opened('#/logs/manager')
  const hidden = main().querySelector('p.logs-status')!
  expect(hidden.getAttribute('role')).toBe('status')
  expect(hidden.classList.contains('visually-hidden')).toBe(true)
  const stripText = main().querySelector('div.logs-strip [role="status"]')!
  const alert = main().querySelector('p.logs-alert')!
  expect(alert.getAttribute('role')).toBe('alert')
  for (const el of [hidden, stripText, alert]) expect(el.textContent).toBe('')
  const bar = main().querySelector('.logs-bar')!
  for (const el of [hidden, stripText, alert, box()!])
    expect(
      bar.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
})

test('LW129.15: the next press of Download empties the alert, before any answer', async () => {
  const h = held()
  const downloads: Answer[] = [refuse(503, 'log-unavailable'), h.answer]
  await opened('#/logs/manager', { downloads })
  const download = within(main()).getByRole('button', {
    name: en('logs-download'),
  })
  fireEvent.click(download)
  await waitFor(() => expect(alertText()).toBe(en('api-log-unavailable')))
  fireEvent.click(download)
  await waitFor(() => expect(alertText()).toBe(''))
})

// ── The sheet (.11, .12, .13, .16) ──────────────────────────────────────

const SHEET = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
const declared = (selector: string, name: string) =>
  rulesOf(SHEET)
    .filter((r) => parts(r.selector).includes(selector))
    .map((r) => declOf(r.body, name))
    .filter((v) => v !== null && v !== undefined)

test.each([
  ['.logs-bar', 'display', 'flex'],
  ['.logs-bar', 'flex-wrap', 'wrap'],
  ['.logs-bar', 'align-items', 'center'],
  ['.logs-bar', 'gap', 'var(--space-2) var(--space-3)'],
  ['.logs-bar', 'padding', 'var(--space-2) var(--space-3)'],
  ['.logs-bar', 'border-bottom', '1px solid var(--control)'],
  ['.logs-filter', 'flex', '1 1 12rem'],
  ['.logs-filter', 'max-width', '24rem'],
  ['.logs-bar h1', 'text-overflow', 'ellipsis'],
  ['.logs-bar h1', 'max-width', '40%'],
  ['.logs-bar h1', 'overflow-wrap', 'anywhere'],
  ['.logs-bar h1', 'font-weight', '600'],
  ['.logs-box', 'flex', '1 1 auto'],
  ['.logs-box', 'min-height', '10rem'],
  ['.logs-box', 'padding', 'var(--space-3)'],
])('LW129.11, .12, .16: the sheet gives %s %s: %s', (selector, name, value) => {
  expect(declared(selector, name)).toContain(value)
})

test('LW129.16: the box has no card look, and main is a 100dvh column', () => {
  for (const name of ['border-radius', 'box-shadow'])
    expect(
      declared('.logs-box', name).filter((v) => v !== 'none' && v !== '0'),
      name,
    ).toEqual([])
  expect(
    declared('.logs-box', 'border').filter((v) => v !== 'none' && v !== '0'),
  ).toEqual([])
  const column = rulesOf(SHEET).filter(
    (r) =>
      declOf(r.body, 'height') === '100dvh' &&
      declOf(r.body, 'flex-direction') === 'column',
  )
  expect(column, 'a column of height 100dvh').not.toEqual([])
  expect(SHEET).not.toMatch(/100dvh\s*-\s*25rem/)
})
