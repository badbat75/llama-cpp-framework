// fe/src/BindChoiceWeb66b.test.tsx
// Brief 66 (fe/briefs/66-bind-choice.md), slice 66b: Settings > Network's Web
// UI section takes the Bind choice and a Port field in place of the Address
// field (criteria BW, section 4), and the PLAN's 66b leftovers from the 66a
// review (the refusal that names a box, the Gateway page's Address row and its
// network line, the Gateway section's legacy Notice, the address line's
// spacing, the verb named by its section). "66b BW.n" is the brief's criterion
// n. The shared control and the Gateway section are 66a's file; every query
// here is limited to one section (test/bindSection.ts) because the page holds
// two Bind choices now. The brief's reworded English is written as literals
// (the harness's EN keeps the text the older suites read until the coder moves
// it); its new English is in EN (test/bff.ts).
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
import {
  en,
  fakeBff,
  held,
  INTERFACES,
  navigate,
  quiet,
  reply,
  settingsWith,
  startAt,
  stubDialog,
  type BffOptions,
  type InterfaceRow,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'
const IFACES = '/api/node/interfaces'
const PUT_WEB = '/api/settings/web.listen'
const PUT_GW = '/api/settings/gateway.listen'
const ALL = en('bind-all')
const ONLY = en('bind-some')
const LEGEND = en('bind-legend')
const WEB_INTRO =
  'Where this web UI listens (Bind and Port in the [Bff] section of bff.ini).'
const LOCAL_SENTENCE =
  'This browser is not on the server machine, and on localhost the web UI answers only there. Only a shell on the server can move it back:'
const MOVED_URL = 'http://192.168.50.210:23601/'

const web = section(en('settings-web-title'))
const gw = section(en('settings-gateway-title'))

/** The loopback interface and eno1 holding only a private address: a choice
 * with eno1 needs no public Notice. */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

let dialogs: ReturnType<typeof stubDialog>

/** The page's host as the browser shows it: jsdom is on `localhost`, the
 * Notices of the confirm depend on a remote host (57 WA.4, 64 LO.9). */
function fromHost(hostname: string) {
  const real = window.location
  vi.stubGlobal(
    'location',
    new Proxy(real, {
      get(target, key) {
        if (key === 'hostname') return hostname
        const value = Reflect.get(target, key) as unknown
        return typeof value === 'function' ? value.bind(target) : value
      },
      set(target, key, value) {
        Reflect.set(target, key, value)
        return true
      },
    }),
  )
}

beforeEach(() => {
  fromHost('aorus.lan')
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  dialogs.restore()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The real shape of the `web.listen` row of GET /api/settings after the
 * conversion (crates/bff/README.md "settings": `value` the retired `Listen`
 * line, null; `bind`, `port`, `legacy`, `revision`, `urls` as
 * `http://<addr>:<port>/`). */
function webRow(
  over: Partial<SettingRow> = {},
  extra: Partial<SettingsBody> = {},
) {
  return settingsWith(
    {
      'web.listen': {
        value: null,
        effective: '127.0.0.1:23601',
        reason: null,
        bind: 'localhost',
        port: 23601,
        legacy: null,
        revision: 'w1',
        urls: ['http://127.0.0.1:23601/'],
        ...over,
      },
    },
    extra,
  )
}

async function open(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: webRow(),
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  return { bff, main: screen.getByRole('main') }
}

/** The page once the Web UI's Listens on group is there. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await web.findByRole('group', { name: LEGEND })
  return r
}

const radio = (name: string) =>
  web.getByRole('radio', { name }) as HTMLInputElement
const box = (name: string) =>
  web.getByRole('checkbox', { name }) as HTMLInputElement
const port = () =>
  web.getByRole('textbox', { name: en('settings-port') }) as HTMLInputElement
const save = () => web.getByRole('button', { name: en('settings-web-save') })
const statusOf = () => web.getByRole('status')

function descOf(el: Element): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

const question = (p: string, words: string) =>
  en('settings-web-move-bind-question', p, words)
/** The confirm group a question text sits in. */
const groupOf = (q: string) =>
  web.getByText(q).closest('[role="group"]') as HTMLElement
const moveBtn = (g: HTMLElement) =>
  within(g).getByRole('button', { name: en('settings-web-move-confirm') })
const cancelBtn = (g: HTMLElement) =>
  within(g).getByRole('button', { name: en('confirm-cancel') })

const webPuts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', PUT_WEB) as {
    body: { value: { bind: string; port: number }; expected: string }
  }[]

function clickSave() {
  const b = save()
  b.focus()
  fireEvent.click(b)
}

/** Opens the Move question: `change` edits the section, Save is clicked and the
 * group named by the question appears. */
async function ask(q: string, change: () => void = () => {}) {
  change()
  clickSave()
  await web.findByText(q)
  return groupOf(q)
}

// ── BW.1: the section as loaded ─────────────────────────────────────────

test('66b BW.1: the Web UI section holds its heading, intro, the Listens on group, Port and Move web UI…, in that order', async () => {
  await loaded()
  const heading = screen.getByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  const order = [
    heading,
    web.getByText(WEB_INTRO),
    web.getByRole('group', { name: LEGEND }),
    port(),
    save(),
  ]
  for (let i = 1; i < order.length; i++)
    expect(
      order[i - 1]!.compareDocumentPosition(order[i]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      `item ${i} after ${i - 1}`,
    ).toBeTruthy()
  expect(save().textContent?.trim(), 'the verb').toBe(en('settings-web-save'))
})

test('66b BW.1: the Address field and its default box are gone from the Web UI section', async () => {
  await open()
  await screen.findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  expect(
    web.queryByRole('textbox', { name: en('settings-address') }),
    'no Address text input',
  ).toBeNull()
  expect(
    web.queryByRole('checkbox', { name: en('field-default') }),
    'no default box',
  ).toBeNull()
})

test('66b BW.1: a saved choice of localhost and eno1 shows Only these with those two ticked, wlan0 not, lines read as in BC.2, and the saved port', async () => {
  await loaded({
    settings: webRow({ bind: 'localhost, eno1', port: 23610 }),
    interfaces: () => reply(200, INTERFACES),
  })
  await web.findByRole('checkbox', { name: 'wlan0' })
  expect(radio(ONLY).checked, 'Only these').toBe(true)
  expect(radio(ALL).checked, 'All').toBe(false)
  expect(box('localhost').checked).toBe(true)
  expect(box('eno1').checked).toBe(true)
  expect(box('wlan0').checked).toBe(false)
  expect(descOf(box('eno1'))).toBe('192.168.50.210, 2001:db8::7 (public)')
  expect(descOf(box('wlan0'))).toBe('down; no address now')
  expect(web.queryByRole('checkbox', { name: 'lo' }), 'no lo row').toBeNull()
  expect(port().value).toBe('23610')
})

test('66b BW.1: a row saved as all shows All checked and every checkbox disabled with its ticks kept', async () => {
  await loaded({ settings: webRow({ bind: 'all' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  expect(radio(ALL).checked).toBe(true)
  for (const name of ['localhost', 'eno1'])
    expect(box(name).disabled).toBe(true)
  fireEvent.click(radio(ONLY))
  expect(box('eno1').disabled, 'enabled again').toBe(false)
})

test('66b BW.1: a saved name the list lacks shows a ticked row saying it is not on this machine now', async () => {
  await loaded({ settings: webRow({ bind: 'eth9' }) })
  const eth9 = (await web.findByRole('checkbox', {
    name: 'eth9',
  })) as HTMLInputElement
  expect(eth9.checked).toBe(true)
  expect(descOf(eth9)).toBe(en('bind-iface-missing'))
})

test('66b BW.1: the two sections share the one interface read at arrival', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  await gw.findByRole('checkbox', { name: 'eno1' })
  expect(bff.to('GET', IFACES)).toHaveLength(1)
})

test('66b BW.1: the reach line follows the selection live, with no save', async () => {
  const { bff } = await loaded({ settings: webRow({ bind: 'localhost' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  expect(descOf(radio(ONLY))).toContain(en('instance-address-local'))
  fireEvent.click(box('eno1'))
  expect(descOf(radio(ONLY))).toContain(en('bind-reach-network'))
  expect(webPuts(bff)).toHaveLength(0)
})

test('66b BW.1: clean, Move web UI… is aria-disabled and a click sends nothing and opens no question; a dirty section arms the leave prompt and a clean one does not', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  expect(save().getAttribute('aria-disabled')).toBe('true')
  clickSave()
  await quiet(bff)
  expect(web.queryByText(question('23601', 'localhost'))).toBeNull()
  expect(webPuts(bff)).toHaveLength(0)
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'clean').toBe(false)
  fireEvent.click(box('eno1'))
  const dirty = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(dirty)
  expect(dirty.defaultPrevented, 'dirty').toBe(true)
  fireEvent.click(box('eno1'))
  const again = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(again)
  expect(again.defaultPrevented, 'ticked and unticked again: clean').toBe(false)
})

test('66b BW.1: the interface read failing shows its line and Read again in the Web UI section, the saved names ticked, and Move still works', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(503, { key: 'client-unavailable', args: [] }),
    settings: webRow({ bind: 'localhost, eno1' }),
    settingsPut: () => reply(204),
  })
  await web.findByText(en('bind-read-failed'))
  expect(web.getByRole('button', { name: en('bind-read-again') })).toBeTruthy()
  expect(box('eno1').checked, 'saved name ticked').toBe(true)
  fireEvent.change(port(), { target: { value: '23611' } })
  const g = await ask(question('23611', 'localhost, eno1'))
  fireEvent.click(moveBtn(g))
  await waitFor(() => expect(webPuts(bff)).toHaveLength(1))
})

// ── BW.2: the question ──────────────────────────────────────────────────

test('66b BW.2: ticking eno1 and pressing Move web UI… opens the group with the question naming port and choice, sends nothing, and focuses Cancel', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.getAttribute('role')).toBe('group')
  expect(webPuts(bff), 'nothing sent').toHaveLength(0)
  expect(document.activeElement, 'Cancel focused').toBe(cancelBtn(g))
})

test('66b BW.2: the group is Move (primary) and Cancel (secondary) in one save-actions row, in a confirm-group, and holds no plain Save', async () => {
  await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.classList.contains('confirm-group')).toBe(true)
  expect(moveBtn(g).classList.contains('primary')).toBe(true)
  expect(moveBtn(g).classList.contains('danger')).toBe(false)
  expect(cancelBtn(g).classList.contains('secondary')).toBe(true)
  const row = cancelBtn(g).parentElement!
  expect(row.classList.contains('save-actions')).toBe(true)
  expect(moveBtn(g).parentElement).toBe(row)
  expect(row.parentElement).toBe(g)
  // The save verb is named by its section (designer, 66a review): Move, never
  // the shared "Save".
  expect(
    within(g).queryByRole('button', { name: en('bind-confirm-save') }),
  ).toBeNull()
  expect(
    within(g).queryByRole('button', {
      name: en('settings-gateway-confirm-save'),
    }),
  ).toBeNull()
  expect(
    Array.from(g.querySelectorAll('button')).map((b) => b.textContent?.trim()),
    'Move, then Cancel',
  ).toEqual([en('settings-web-move-confirm'), en('confirm-cancel')])
})

test('66b BW.2: a changed port alone asks with the saved choice words, and All asks with bind-words-all', async () => {
  await loaded({ settings: webRow({ bind: 'localhost' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  await ask(question('23611', 'localhost'), () =>
    fireEvent.change(port(), { target: { value: '23611' } }),
  )
  cleanup()
  startAt('#/')
  await loaded({ settings: webRow({ bind: 'localhost' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
})

test('66b BW.2: the retired questions are gone from the question text', async () => {
  await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.textContent).not.toContain('http://')
  expect(g.textContent).not.toContain(
    'Move the web UI? The web service restarts',
  )
})

test('66b BW.2: Cancel closes the group, sends nothing and returns the focus to Move web UI…; Escape closes it too', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  const g = await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.click(cancelBtn(g))
  expect(web.queryByText(q), 'closed').toBeNull()
  await waitFor(() => expect(document.activeElement).toBe(save()))
  const g2 = await ask(q)
  fireEvent.keyDown(cancelBtn(g2), { key: 'Escape', code: 'Escape' })
  expect(web.queryByText(q), 'closed by Escape').toBeNull()
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(0)
})

test('66b BW.2: an edit of the choice or the port closes an open group silently, the focus not moving to Move web UI…', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.change(port(), { target: { value: '23612' } })
  expect(web.queryByText(q), 'closed by the edit').toBeNull()
  expect(document.activeElement).not.toBe(save())
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(0)
})

test('66b BW.2: a second click while the group is open leaves one group', async () => {
  await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.click(save())
  expect(web.queryAllByRole('group', { name: /Move the web UI/ })).toHaveLength(
    1,
  )
})

test('66b BW.2: Nothing ticked under Only these shows bind-error-none, focuses localhost marked invalid, opens no group and sends nothing', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('localhost'))
  clickSave()
  const msg = await web.findByText(en('bind-error-none'))
  expect(msg.closest('[role="alert"]')).not.toBeNull()
  expect(document.activeElement).toBe(box('localhost'))
  expect(box('localhost').getAttribute('aria-invalid')).toBe('true')
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(0)
})

test.each([
  ['80a', 'field-error-port'],
  ['70000', 'field-error-port'],
  ['', 'field-error-required'],
])(
  '66b BW.2: the port %j shows %s on the port input, opens no group and sends nothing',
  async (value, key) => {
    const { bff } = await loaded()
    await web.findByRole('checkbox', { name: 'eno1' })
    fireEvent.change(port(), { target: { value } })
    clickSave()
    await web.findByText(en(key))
    expect(document.activeElement).toBe(port())
    expect(port().getAttribute('aria-invalid')).toBe('true')
    expect(web.queryByRole('group', { name: /Move the web UI/ })).toBeNull()
    await quiet(bff)
    expect(webPuts(bff)).toHaveLength(0)
  },
)

test('66b BW.2: Enter in the port input neither opens the question nor sends the write', async () => {
  const { bff } = await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.change(port(), { target: { value: '23611' } })
  fireEvent.keyDown(port(), { key: 'Enter', code: 'Enter' })
  await quiet(bff)
  expect(web.queryByText(question('23611', 'localhost'))).toBeNull()
  expect(webPuts(bff)).toHaveLength(0)
})

// ── BW.3: the Notices ───────────────────────────────────────────────────

test('66b BW.3: ticking the public eno1 shows bind-public-web naming 2001:db8::7 in the group, the group described by it', async () => {
  await loaded({ interfaces: () => reply(200, INTERFACES) })
  await web.findByRole('checkbox', { name: 'wlan0' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  const text = en('bind-public-web', '2001:db8::7')
  expect(within(g).getByText(text)).toBeTruthy()
  expect(descOf(g)).toContain(text)
})

test('66b BW.3: All on a machine with a public address shows the public Notice with that address', async () => {
  await loaded({ interfaces: () => reply(200, INTERFACES) })
  await web.findByRole('checkbox', { name: 'wlan0' })
  const g = await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
  expect(within(g).getByText(en('bind-public-web', '2001:db8::7'))).toBeTruthy()
})

test('66b BW.3: a private-only choice shows no public Notice, but the group still opens', async () => {
  await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.textContent).not.toContain('Public address in this choice')
})

test('66b BW.3: from a remote page, localhost alone shows the local Notice: the reworded sentence, then the way-back command with the saved bind written without spaces and the saved port', async () => {
  await loaded({ settings: webRow({ bind: 'localhost, eno1' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.textContent).toContain(LOCAL_SENTENCE)
  const command = en(
    'settings-web-moved-bind-command',
    'localhost,eno1',
    '23601',
  )
  expect(command).toBe(
    'pai node set web-listen --bind localhost,eno1 --port 23601',
  )
  const code = Array.from(g.querySelectorAll('code')).find(
    (c) => c.textContent === command,
  )
  expect(code, 'the command in a code element').toBeTruthy()
})

test.each(['localhost', '127.0.0.1', '[::1]'])(
  '66b BW.3: the local Notice never shows from the loopback page %s',
  async (host) => {
    fromHost(host)
    await loaded({ settings: webRow({ bind: 'localhost, eno1' }) })
    await web.findByRole('checkbox', { name: 'eno1' })
    const g = await ask(question('23601', 'localhost'), () =>
      fireEvent.click(box('eno1')),
    )
    expect(g.textContent).not.toContain('This browser is not on the server')
  },
)

test('66b BW.3: a choice that is not localhost alone shows no local Notice from a remote page', async () => {
  await loaded({ settings: webRow({ bind: 'localhost, eno1' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
  expect(g.textContent).not.toContain('This browser is not on the server')
})

test('66b BW.3: saved localhost alone and a new choice with eno1 (private) shows the network Notice with the choice words', async () => {
  await loaded({ settings: webRow({ bind: 'localhost' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(
    within(g).getByText(
      en('settings-web-move-bind-network', 'localhost, eno1'),
    ),
  ).toBeTruthy()
})

test('66b BW.3: the network Notice gives way to the public one, and is not shown when the saved choice is not localhost alone', async () => {
  await loaded({
    settings: webRow({ bind: 'localhost' }),
    interfaces: () => reply(200, INTERFACES),
  })
  await web.findByRole('checkbox', { name: 'wlan0' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  expect(g.textContent, 'public instead').not.toContain(
    en('settings-web-move-bind-network', 'localhost, eno1'),
  )
  expect(within(g).getByText(en('bind-public-web', '2001:db8::7'))).toBeTruthy()
  cleanup()
  startAt('#/')
  await loaded({ settings: webRow({ bind: 'eno1' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g2 = await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
  expect(g2.textContent).not.toContain(
    en('settings-web-move-bind-network', en('bind-words-all')),
  )
})

test('66b BW.3: the unsaved Notice shows while the Gateway section is dirty and goes when it is clean again', async () => {
  await loaded()
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  await ask(q, () => fireEvent.click(box('eno1')))
  expect(groupOf(q).textContent).not.toContain(en('settings-web-move-unsaved'))
  fireEvent.change(gw.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23605' },
  })
  // The Gateway edit closes nothing in the Web UI's group (another section).
  await waitFor(() =>
    expect(groupOf(q).textContent).toContain(en('settings-web-move-unsaved')),
  )
  fireEvent.change(gw.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23600' },
  })
  await waitFor(() =>
    expect(groupOf(q).textContent).not.toContain(
      en('settings-web-move-unsaved'),
    ),
  )
})

// ── BW.4: the request and the Moved panel ───────────────────────────────

test('66b BW.4: Move sends one PUT {value: {bind, port}, expected: revision}, localhost first, the port a number, as JSON', async () => {
  let headers: HeadersInit | undefined
  const { bff } = await loaded({
    settingsPut: (init) => {
      headers = init?.headers
      return reply(204)
    },
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23611', 'localhost, eno1'), () => {
    fireEvent.click(box('eno1'))
    fireEvent.change(port(), { target: { value: '23611' } })
  })
  fireEvent.click(moveBtn(g))
  await waitFor(() => expect(webPuts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(1)
  expect(webPuts(bff)[0]!.body).toEqual({
    value: { bind: 'localhost, eno1', port: 23611 },
    expected: 'w1',
  })
  expect(new Headers(headers).get('Content-Type')).toBe('application/json')
})

test('66b BW.4: All sends the bind all', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
  fireEvent.click(moveBtn(g))
  await waitFor(() => expect(webPuts(bff)).toHaveLength(1))
  expect(webPuts(bff)[0]!.body.value).toEqual({ bind: 'all', port: 23601 })
})

test('66b BW.4: while the write runs the status says Moving, Move, Cancel and the button are aria-disabled, Escape does nothing, and one PUT only is sent', async () => {
  const pending = held()
  const { bff } = await loaded({ settingsPut: pending.answer })
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  const g = await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.click(moveBtn(g))
  await waitFor(() =>
    expect(statusOf().textContent).toBe(en('settings-web-moving')),
  )
  for (const el of [moveBtn(g), cancelBtn(g), save()])
    expect(el.getAttribute('aria-disabled')).toBe('true')
  fireEvent.keyDown(moveBtn(g), { key: 'Escape', code: 'Escape' })
  expect(web.queryByText(q), 'Escape does nothing').not.toBeNull()
  fireEvent.click(moveBtn(g))
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(1)
})

test('66b BW.4: a write unanswered for 120 s shows request-failed in the section alert', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const pending = held()
  await loaded({ settingsPut: pending.answer })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', 'localhost, eno1'), () =>
    fireEvent.click(box('eno1')),
  )
  fireEvent.click(moveBtn(g))
  await vi.advanceTimersByTimeAsync(120_000)
  expect(await web.findByText(en('request-failed'))).toBeTruthy()
})

/** Moves to eno1 and reads the Moved panel's command text. */
async function movedCommand(options: BffOptions) {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
    ...options,
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23601', en('bind-words-all')), () =>
    fireEvent.click(radio(ALL)),
  )
  fireEvent.click(moveBtn(g))
  await within(main).findByRole('heading', {
    level: 1,
    name: en('settings-web-moved-title'),
  })
  return {
    link: document.getElementById('moved-link') as HTMLAnchorElement | null,
    command: document.getElementById('moved-command'),
  }
}

test('66b BW.4: a 200 {url} shows the panel with the answer url, and the way back is the saved bind without spaces and the saved port', async () => {
  const { link, command } = await movedCommand({
    settings: webRow({ bind: 'localhost, eno1' }),
  })
  expect(link?.getAttribute('href')).toBe(MOVED_URL)
  expect(command?.tagName).toBe('CODE')
  expect(command?.textContent?.trim()).toBe(
    'pai node set web-listen --bind localhost,eno1 --port 23601',
  )
  expect(command?.textContent).toBe(
    en('settings-web-moved-bind-command', 'localhost,eno1', '23601'),
  )
})

test('66b BW.4: a saved all gives the way back --bind all at the saved port', async () => {
  const { main } = await loaded({
    settings: webRow({ bind: 'all' }),
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  // All is already chosen on this row, so the Port makes the section dirty.
  const g = await ask(question('23611', en('bind-words-all')), () =>
    fireEvent.change(port(), { target: { value: '23611' } }),
  )
  fireEvent.click(moveBtn(g))
  await within(main).findByRole('heading', {
    level: 1,
    name: en('settings-web-moved-title'),
  })
  expect(document.getElementById('moved-command')?.textContent?.trim()).toBe(
    'pai node set web-listen --bind all --port 23601',
  )
})

test('66b BW.4: a row whose saved value was a legacy literal keeps the literal way back', async () => {
  const { command } = await movedCommand({
    settings: webRow({
      bind: null,
      legacy: '127.0.0.1:23601',
      port: 23601,
      urls: [],
    }),
  })
  expect(command?.textContent?.trim()).toBe(
    en('settings-web-moved-command', '127.0.0.1:23601'),
  )
  expect(command?.textContent).toContain(
    'pai node set web-listen 127.0.0.1:23601',
  )
})

// ── BW.5: a 204 changed nothing ─────────────────────────────────────────
// Defensive path: today's bff (`moved_bind_answer`, node.rs) answers 200 `{url}` for
// every web.listen bind write, so a 204 is not reachable from it; the clean button
// already blocks an unchanged choice.

test("66b BW.5 (defensive, not reachable from today's bff): a 204 closes the group with no panel, reads again, says the web UI already listens there with the fresh port and choice, and focuses Move web UI…", async () => {
  let reads = 0
  const { bff } = await loaded({
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? webRow()
          : webRow({ bind: 'localhost, eno1', port: 23605, revision: 'w2' }),
      )
    },
    settingsPut: () => reply(204),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  const g = await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.click(moveBtn(g))
  await waitFor(() =>
    expect(statusOf().textContent).toBe(
      en('settings-web-bind-unchanged', '23605', 'localhost, eno1'),
    ),
  )
  expect(web.queryByText(q), 'group closed').toBeNull()
  expect(document.getElementById('moved'), 'no panel').toBeNull()
  expect(bff.to('GET', GET)).toHaveLength(2)
  await waitFor(() => expect(document.activeElement).toBe(save()))
  expect(save().getAttribute('aria-disabled'), 'clean').toBe('true')
})

// ── BW.6: refusals ──────────────────────────────────────────────────────

/** A web save refused with the answer `status` and `body`. */
async function refusedWeb(
  status: number,
  body: Record<string, unknown>,
  extra: BffOptions = {},
) {
  const r = await loaded({
    settings: webRow({ bind: 'localhost, eno1' }),
    settingsPut: () => reply(status, body),
    ...extra,
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23611', 'localhost, eno1')
  const g = await ask(q, () =>
    fireEvent.change(port(), { target: { value: '23611' } }),
  )
  fireEvent.click(moveBtn(g))
  return { ...r, q }
}

test('66b BW.6: bind-interface-unknown naming the saved eno1 marks and focuses eno1, not the first ticked box, closes the group first and reads the list again', async () => {
  const { bff, q } = await refusedWeb(422, {
    key: 'bind-interface-unknown',
    args: ['eno1'],
    field: 'web.listen',
  })
  await web.findByText(en('api-bind-interface-unknown', 'eno1'))
  expect(web.queryByText(q), 'group closed').toBeNull()
  expect(box('localhost').checked && box('eno1').checked, 'both ticked').toBe(
    true,
  )
  expect(document.activeElement, 'focus').toBe(box('eno1'))
  expect(box('eno1').getAttribute('aria-invalid')).toBe('true')
  expect(box('localhost').getAttribute('aria-invalid')).toBeNull()
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
  await waitFor(() => expect(document.activeElement).toBe(box('eno1')))
})

test('66b BW.6: bind-interface-unknown naming a box that is not ticked marks the first ticked box', async () => {
  await refusedWeb(422, {
    key: 'bind-interface-unknown',
    args: ['wlan9'],
    field: 'web.listen',
  })
  await web.findByText(en('api-bind-interface-unknown', 'wlan9'))
  expect(document.activeElement).toBe(box('localhost'))
  expect(box('localhost').getAttribute('aria-invalid')).toBe('true')
})

test('66b BW.6: bind-interface-unknown under All marks the All radio', async () => {
  const bff = fakeBff({
    settings: webRow({ bind: 'all' }),
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () =>
      reply(422, {
        key: 'bind-interface-unknown',
        args: ['eno1'],
        field: 'web.listen',
      }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await web.findByRole('group', { name: LEGEND })
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.change(port(), { target: { value: '23611' } })
  const g = await ask(question('23611', en('bind-words-all')))
  fireEvent.click(moveBtn(g))
  await web.findByText(en('api-bind-interface-unknown', 'eno1'))
  expect(document.activeElement).toBe(radio(ALL))
  expect(radio(ALL).getAttribute('aria-invalid')).toBe('true')
  expect(bff.to('PUT', PUT_WEB)).toHaveLength(1)
})

test('66b BW.6 (gateway): bind-interface-unknown naming the saved eno1 marks eno1, the second of two ticked boxes, not localhost', async () => {
  const b2 = fakeBff({
    settings: settingsWith({
      'gateway.listen': {
        bind: 'localhost, eno1',
        port: 23600,
        revision: 'g1',
      },
    }),
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () =>
      reply(422, {
        key: 'bind-interface-unknown',
        args: ['eno1'],
        field: 'gateway.listen',
      }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.change(gw.getByRole('textbox', { name: en('settings-port') }), {
    target: { value: '23601' },
  })
  fireEvent.click(gw.getByRole('button', { name: en('settings-gateway-save') }))
  await gw.findByText(en('api-bind-interface-unknown', 'eno1'))
  const eno1 = gw.getByRole('checkbox', { name: 'eno1' }) as HTMLInputElement
  const localhost = gw.getByRole('checkbox', { name: 'localhost' })
  expect(document.activeElement, 'focus').toBe(eno1)
  expect(eno1.getAttribute('aria-invalid')).toBe('true')
  expect(localhost.getAttribute('aria-invalid')).toBeNull()
  expect(b2.to('PUT', PUT_GW)).toHaveLength(1)
})

test.each([
  ['bind-loopback-interface', [], 'api-bind-loopback-interface'],
  ['bind-invalid', [], 'api-bind-invalid'],
  ['bind-no-address', [], 'api-bind-no-address'],
])(
  '66b BW.6: the refusal %s shows its text on the choice, the group closed first',
  async (key, args, text) => {
    const { q } = await refusedWeb(422, { key, args, field: 'web.listen' })
    await web.findByText(en(text))
    expect(web.queryByText(q)).toBeNull()
    expect(document.activeElement).toBe(box('localhost'))
  },
)

test.each([
  ['node-listen-invalid', [], 'settings-port-out-of-range', []],
  [
    'node-port-in-engine-range',
    ['23611', '23620-23699'],
    'api-node-port-in-engine-range',
    ['23611', '23620-23699'],
  ],
  ['node-listen-unavailable', [], 'settings-bind-unavailable', ['23611']],
  ['bff-port-in-use', [], 'api-bff-port-in-use', []],
  ['gateway-port-in-use', [], 'api-gateway-port-in-use', []],
  ['address-in-use', ['Edge'], 'settings-port-held-instance', ['Edge']],
])(
  '66b BW.6: the refusal %s shows %s under the port, focus on the port input, group closed first',
  async (key, args, text, textArgs) => {
    const { q } = await refusedWeb(422, { key, args, field: 'web.listen' })
    await web.findByText(en(text, ...textArgs))
    expect(web.queryByText(q), 'group closed').toBeNull()
    expect(document.activeElement).toBe(port())
    expect(port().getAttribute('aria-invalid')).toBe('true')
  },
)

test('66b BW.6: a 409 node-setting-changed reads again, shows the clash line with port and choice words and Use this value, and keeps the typed port', async () => {
  let reads = 0
  await refusedWeb(
    409,
    { key: 'node-setting-changed', args: [] },
    {
      settings: () => {
        reads += 1
        return reply(
          200,
          reads === 1
            ? webRow({ bind: 'localhost, eno1' })
            : webRow({ bind: 'all', port: 23605, revision: 'w2' }),
        )
      },
    },
  )
  await web.findByRole('button', { name: en('field-use-elsewhere') })
  expect(document.querySelector('.field-elsewhere')?.textContent).toBe(
    en(
      'field-changed-elsewhere',
      en('bind-clash-value', '23605', en('bind-words-all')),
    ),
  )
  expect(port().value, 'typed port kept').toBe('23611')
})

test.each([
  [503, 'client-unavailable', 'api-client-unavailable'],
  [504, 'client-timeout', 'write-timeout'],
  [502, 'client-service-failed', 'request-failed'],
])(
  '66b BW.6: a write answered %i %s shows its text in the section alert, the group closed first, the typed port kept',
  async (status, key, text) => {
    const { q } = await refusedWeb(status, { key, args: [] })
    const alert = await web.findByText(en(text))
    expect(alert.getAttribute('role')).toBe('alert')
    expect(web.queryByText(q)).toBeNull()
    expect(port().value).toBe('23611')
  },
)

test('66b BW.6: a network failure shows request-failed and closes the group; the next Move opens the question again', async () => {
  const bff = fakeBff({
    settings: webRow(),
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await web.findByRole('checkbox', { name: 'eno1' })
  const q = question('23601', 'localhost, eno1')
  const g = await ask(q, () => fireEvent.click(box('eno1')))
  fireEvent.click(moveBtn(g))
  await web.findByText(en('request-failed'))
  expect(web.queryByText(q)).toBeNull()
  clickSave()
  await web.findByText(q)
  expect(bff.to('PUT', PUT_WEB)).toHaveLength(1)
})

test('66b BW.6: a 401 shows session-ended-retry with Sign in after it, the group closed and the choice kept', async () => {
  const { q } = await refusedWeb(401, { key: 'session-required', args: [] })
  const alert = await web.findByText(en('session-ended-retry'))
  const signIn = web.getByRole('button', { name: en('session-sign-in') })
  expect(
    alert.compareDocumentPosition(signIn) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(web.queryByText(q)).toBeNull()
  expect(box('eno1').checked).toBe(true)
})

test('66b BW.6: a 403 ends the session: the sign-in page answers in place of the Network page', async () => {
  await refusedWeb(403, { key: 'session-not-administrator', args: [] })
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
})

// ── BW.7: an earlier address ────────────────────────────────────────────

const LEGACY_WEB = {
  bind: null,
  legacy: '127.0.0.1:23601',
  port: 23601,
  revision: 'w1',
  urls: [],
} as Partial<SettingRow>

test('66b BW.7: a legacy row shows no mode chosen, the Notice naming bff.ini and the literal, and the literal port', async () => {
  await loaded({ settings: webRow(LEGACY_WEB) })
  await web.findByRole('checkbox', { name: 'eno1' })
  expect(radio(ALL).checked).toBe(false)
  expect(radio(ONLY).checked).toBe(false)
  expect(
    web.getByText(en('settings-bind-legacy', 'bff.ini', '127.0.0.1:23601')),
  ).toBeTruthy()
  expect(port().value).toBe('23601')
  expect(box('eno1').disabled, 'checkboxes enabled').toBe(false)
  expect(box('eno1').checked).toBe(false)
})

test('66b BW.7: Move with no mode chosen shows bind-error-choose on the All radio and sends nothing', async () => {
  const { bff } = await loaded({ settings: webRow(LEGACY_WEB) })
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.change(port(), { target: { value: '23611' } })
  clickSave()
  await web.findByText(en('bind-error-choose'))
  expect(document.activeElement).toBe(radio(ALL))
  expect(radio(ALL).getAttribute('aria-invalid')).toBe('true')
  await quiet(bff)
  expect(webPuts(bff)).toHaveLength(0)
})

test('66b gateway legacy: a gateway row holding an earlier literal shows the Notice naming gateway.ini and the literal, no mode chosen, the literal port, and the Notice goes once the converted row is read', async () => {
  let converted = false
  await open({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () => {
      converted = true
      return reply(204)
    },
    settings: () =>
      reply(
        200,
        converted
          ? settingsWith({
              'gateway.listen': { bind: 'all', port: 23600, revision: 'g2' },
            })
          : settingsWith({
              'gateway.listen': {
                bind: null,
                legacy: '10.1.2.3:23600',
                port: 23600,
                revision: 'g1',
                urls: [],
              },
            }),
      ),
  })
  await gw.findByRole('group', { name: LEGEND })
  await gw.findByRole('checkbox', { name: 'eno1' })
  const legacy = en('settings-bind-legacy', 'gateway.ini', '10.1.2.3:23600')
  expect(gw.getByText(legacy)).toBeTruthy()
  expect(
    (gw.getByRole('radio', { name: ALL }) as HTMLInputElement).checked,
  ).toBe(false)
  expect(
    (gw.getByRole('textbox', { name: en('settings-port') }) as HTMLInputElement)
      .value,
  ).toBe('23600')
  fireEvent.click(gw.getByRole('radio', { name: ALL }))
  fireEvent.click(gw.getByRole('button', { name: en('settings-gateway-save') }))
  await waitFor(() => expect(gw.queryByText(legacy), 'Notice gone').toBeNull())
})

// ── The Gateway page's Address row and network line (PLAN, designer A2) ─────

async function gatewayPage(over: Partial<SettingRow>) {
  startAt('#/settings/gateway')
  fakeBff({
    settings: settingsWith({
      'gateway.listen': {
        revision: 'g1',
        urls: ['http://127.0.0.1:23600/'],
        ...over,
      },
    }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await waitFor(() =>
    expect(document.querySelector('dl.assets'), 'the page').not.toBeNull(),
  )
  const dl = document.querySelector('dl.assets') as HTMLElement
  const dt = Array.from(dl.querySelectorAll('dt')).find(
    (d) => d.textContent === en('settings-address'),
  )!
  return { dl, dd: dt.nextElementSibling as HTMLElement }
}

test.each([
  ['localhost, eno1', 23600, 'localhost, eno1'],
  ['all', 23611, en('bind-words-all')],
  ['localhost', 23600, 'localhost'],
])(
  '66b gateway page: a row with bind %s and port %i reads "port N on choice" in the Address row, not the effective address',
  async (bind, p, words) => {
    const { dd } = await gatewayPage({
      bind,
      port: p,
      effective: '10.9.9.9:1',
      value: null,
    })
    expect(dd.textContent?.trim()).toBe(
      en('bind-clash-value', String(p), words),
    )
    expect(dd.textContent).not.toContain('10.9.9.9')
  },
)

test('66b gateway page: a row with no bind (an unconverted literal) keeps the effective address in the Address row', async () => {
  const { dd } = await gatewayPage({
    bind: null,
    port: null,
    value: '10.1.2.3:23600',
    effective: '10.1.2.3:23600',
    urls: [],
  })
  expect(dd.textContent?.trim()).toBe('10.1.2.3:23600')
})

test.each([
  // [bind, effective, the line]: the line follows bind, never effective.
  ['localhost', '10.1.2.3:23600', 'local'],
  ['localhost, eno1', '127.0.0.1:23600', 'network'],
  ['all', '127.0.0.1:23600', 'network'],
  ['eno1', '127.0.0.1:23600', 'network'],
])(
  '66b gateway page: bind %s with effective %s shows the %s line after the list',
  async (bind, effective, kind) => {
    const { dl } = await gatewayPage({
      bind,
      port: 23600,
      effective,
      value: null,
    })
    const line = dl.nextElementSibling
    expect(line?.tagName).toBe('P')
    expect(line?.textContent?.trim()).toBe(
      kind === 'local'
        ? en('instance-address-local')
        : en('settings-gateway-network'),
    )
  },
)

test('66b gateway page: with no bind the line still follows the effective address', async () => {
  const { dl } = await gatewayPage({
    bind: null,
    port: null,
    value: '127.0.0.1:23600',
    effective: '127.0.0.1:23600',
    urls: [],
  })
  expect(dl.nextElementSibling?.textContent?.trim()).toBe(
    en('instance-address-local'),
  )
})

// ── The address lines' spacing (designer, 66a review): CSS read as text ─────

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

/** Top-level rules (selector, body) outside at-rules, in sheet order. */
function topRules(): { selector: string; body: string }[] {
  const out: { selector: string; body: string }[] = []
  const text = CSS.replace(/\/\*[\s\S]*?\*\//g, '')
  let depth = 0
  let start = 0
  let sel = ''
  for (let i = 0; i < text.length; i++) {
    const c = text[i]
    if (c === '{') {
      if (depth === 0) sel = text.slice(start, i).trim()
      depth++
    } else if (c === '}') {
      depth--
      if (depth === 0) {
        if (!sel.startsWith('@'))
          out.push({
            selector: sel,
            body: text.slice(text.indexOf('{', start) + 1, i),
          })
        start = i + 1
      }
    }
  }
  return out
}

test('66b spacing: the address line of a bind row sits at most --space-1 under its name (the row of a devices-rows list sets a row gap of var(--space-1))', () => {
  const rules = topRules().filter(
    (r) =>
      /\.devices-rows\s*>\s*li\s*$/.test(r.selector) &&
      /(^|[;\s])(row-)?gap\s*:/.test(r.body),
  )
  const gaps = rules.flatMap((r) =>
    Array.from(r.body.matchAll(/(?:^|[;\s])(?:row-)?gap\s*:\s*([^;]+)/g)).map(
      (m) => m[1]!.trim(),
    ),
  )
  expect(gaps.length, 'a gap on the rows of .devices-rows').toBeGreaterThan(0)
  expect(
    gaps.at(-1)!.startsWith('var(--space-1)'),
    `the last gap is ${gaps.at(-1)}`,
  ).toBe(true)
})

test('66b spacing: the rows of the bind list are --space-2 apart (a flex or grid list with gap var(--space-2), or a margin/padding of var(--space-2) between the rows)', () => {
  const rules = topRules()
  const flexList = rules.some(
    (r) =>
      /\.devices-rows\s*$/.test(r.selector) &&
      /display\s*:\s*(flex|grid)/.test(r.body) &&
      /gap\s*:\s*var\(--space-2\)/.test(r.body),
  )
  const between = rules.some(
    (r) =>
      /\.devices-rows\s*>\s*li\s*(\+|~)\s*li\s*$|\.devices-rows\s*>\s*li:not\(:first-child\)\s*$/.test(
        r.selector,
      ) &&
      /(margin-top|margin-block-start|padding-top|padding-block-start)\s*:\s*var\(--space-2\)/.test(
        r.body,
      ),
  )
  expect(flexList || between, 'rows spaced by --space-2').toBe(true)
})

// ── BW.7 review: the legacy Notice above the control, no empty reach line ───

const LEGACY_GATEWAY = settingsWith({
  'gateway.listen': {
    bind: null,
    legacy: '10.1.2.3:23600',
    port: 23600,
    revision: 'g1',
    urls: [],
  },
})

function precedes(a: Node, b: Node): boolean {
  return (a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING) !== 0
}

test('66b BW.7 review: the web legacy Notice sits inside the field, above the All radio', async () => {
  await loaded({ settings: webRow(LEGACY_WEB) })
  await web.findByRole('checkbox', { name: 'eno1' })
  const notice = web.getByText(
    en('settings-bind-legacy', 'bff.ini', '127.0.0.1:23601'),
  )
  const field = web.getByRole('group', { name: LEGEND })
  expect(field.contains(notice), 'inside the field').toBe(true)
  expect(precedes(notice, radio(ALL)), 'above the All radio').toBe(true)
  expect(precedes(notice, box('eno1')), 'above the list').toBe(true)
})

test('66b BW.7 review: the gateway legacy Notice sits inside the field, above the All radio', async () => {
  await open({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: () => reply(200, LEGACY_GATEWAY),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  const notice = gw.getByText(
    en('settings-bind-legacy', 'gateway.ini', '10.1.2.3:23600'),
  )
  const field = gw.getByRole('group', { name: LEGEND })
  expect(field.contains(notice), 'inside the field').toBe(true)
  expect(precedes(notice, gw.getByRole('radio', { name: ALL })), 'above').toBe(
    true,
  )
  expect(precedes(notice, gw.getByRole('checkbox', { name: 'eno1' }))).toBe(
    true,
  )
})

test('66b BW.7 review: with no mode chosen no reach line is rendered, in both sections', async () => {
  await open({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: settingsWith({
      'web.listen': {
        bind: null,
        legacy: '127.0.0.1:23601',
        port: 23601,
        revision: 'w1',
        urls: [],
      },
      'gateway.listen': {
        bind: null,
        legacy: '10.1.2.3:23600',
        port: 23600,
        revision: 'g1',
        urls: [],
      },
    }),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  for (const s of [web, gw]) {
    const field = s.getByRole('group', { name: LEGEND })
    expect(field.querySelectorAll('[id$="-reach"]')).toHaveLength(0)
    expect(field.querySelectorAll('p.intro:empty')).toHaveLength(0)
  }
  fireEvent.click(radio(ALL))
  expect(
    web.getByRole('group', { name: LEGEND }).querySelectorAll('[id$="-reach"]'),
  ).toHaveLength(1)
})

// ── 66b review2 ─────────────────────────────────────────────────────────

const WITH_SPACE: InterfaceRow[] = [
  ...PRIVATE_ONLY,
  {
    name: 'Ethernet 2',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]
const SPACED_COMMAND =
  "pai node set web-listen --bind 'localhost,Ethernet 2' --port 23601"

test('66b review2: the Moved panel keeps the space inside an interface name, the whole bind one quoted shell word', async () => {
  const { command } = await movedCommand({
    interfaces: () => reply(200, WITH_SPACE),
    settings: webRow({ bind: 'localhost, Ethernet 2' }),
  })
  expect(command?.textContent?.trim()).toBe(SPACED_COMMAND)
})

test('66b review2: the local Notice keeps the space inside an interface name, the whole bind one quoted shell word', async () => {
  await loaded({
    interfaces: () => reply(200, WITH_SPACE),
    settings: webRow({ bind: 'localhost, Ethernet 2' }),
  })
  await web.findByRole('checkbox', { name: 'Ethernet 2' })
  const g = await ask(question('23601', 'localhost'), () =>
    fireEvent.click(box('Ethernet 2')),
  )
  const code = Array.from(g.querySelectorAll('code')).find((c) =>
    c.textContent?.includes('--bind'),
  )
  expect(code?.textContent?.trim()).toBe(SPACED_COMMAND)
})

test('66b review2: after a 5xx the focus goes to the Save button', async () => {
  await refusedWeb(502, { key: 'client-service-failed', args: [] })
  await web.findByText(en('request-failed'))
  await waitFor(() => expect(document.activeElement).toBe(save()))
})

test('66b review2: after a network failure the focus goes to the Save button', async () => {
  await loaded({
    settings: webRow({ bind: 'localhost, eno1' }),
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  const g = await ask(question('23611', 'localhost, eno1'), () =>
    fireEvent.change(port(), { target: { value: '23611' } }),
  )
  fireEvent.click(moveBtn(g))
  await web.findByText(en('request-failed'))
  await waitFor(() => expect(document.activeElement).toBe(save()))
})

test('66b review2: with no mode chosen no aria-describedby in either section points to an absent element', async () => {
  await open({
    settings: settingsWith({
      'web.listen': {
        bind: null,
        legacy: '127.0.0.1:23601',
        port: 23601,
        revision: 'w1',
        urls: [],
      },
      'gateway.listen': {
        bind: null,
        legacy: '10.1.2.3:23600',
        port: 23600,
        revision: 'g1',
        urls: [],
      },
    }),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  for (const s of [web, gw]) {
    const field = s.getByRole('group', { name: LEGEND })
    const refs = Array.from(
      field.querySelectorAll('[aria-describedby]'),
    ).flatMap((el) => (el.getAttribute('aria-describedby') ?? '').split(/\s+/))
    for (const id of refs.filter((r) => r !== ''))
      expect(document.getElementById(id), `#${id} exists`).not.toBeNull()
  }
  expect(radio(ALL).hasAttribute('aria-describedby')).toBe(true)
})

test('66b review2: the retired SaveSection gateway strings are gone from en_US.json', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  for (const key of [
    'settings-gateway-saved-restarting',
    'settings-gateway-saved-stopped',
  ])
    expect(key in file, key).toBe(false)
  // settings-gateway-restart-failed stays: GatewayBindSection uses it.
})
