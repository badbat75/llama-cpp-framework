// fe/src/SettingsWebMove57.test.tsx
// Brief 57 (fe/briefs/57-web-address-save.md), slice NS5d: the Network page's
// Web UI address saved as a Section save whose "Move web UI…" asks first, and
// after a 200 the app shows one terminal panel with the new address. "57 WA.n"
// is the brief's criterion n. WA.12's classes are pinned at the end; its pixels
// (widths, spacing, centring) are the UX check's: jsdom draws no boxes (report).
//
// Amended by 66b (fe/briefs/66-bind-choice.md section 4): the Web UI's Address
// field, its default box and its typed target are retired by the Bind choice, so
// the tests that typed an address, asked for its url, read the row's effective
// address or pinned the field's refusals, tab order and notes are gone from this
// file; the Bind choice's equivalents are BindChoiceWeb66b.test.tsx (BW.1 to
// BW.7). What stays is what 66 keeps: the terminal Moved panel, the silence after
// the move, the reworded strings, the group's classes and the confirm's command
// structure (64 LO.8, LO.9, LO2b), now reached through the Bind choice.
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
  before,
  en,
  fakeBff,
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

const web = section(en('settings-web-title'))

/** The real `web.listen` row after the conversion (BL5s): `bind`, `port`,
 * `legacy`, `revision` and `urls` beside the file's own fields. */
function webRow(
  over: Partial<SettingRow> = {},
  extra: Partial<SettingsBody> = {},
): SettingsBody {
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

/** The page's host as the browser shows it (`location.hostname`). jsdom fixes
 * its own host at `localhost`, so the global is stood in for, as
 * InstanceAddressLink24 does. */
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

/** lo and eno1 holding only a private address: no public Notice shows. */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

const MOVED_URL = 'http://[fd12:3456:789a:1::abcd]:23611/'

let dialogs: ReturnType<typeof stubDialog>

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

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = HASH) {
  const bff = fakeBff({ settings: webRow(), ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  return { bff, main: screen.getByRole('main') }
}

/** The page once its read landed: the Web UI heading is there. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await within(r.main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  return r
}

/** The element of a field by its id; a missing one fails by name. */
function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = (name: string) =>
  web.getByRole('checkbox', { name }) as HTMLInputElement
const save = () => web.getByRole('button', { name: en('settings-web-save') })
/** The Move question's group (named by its question), or null. */
const group = () =>
  web.queryByRole('group', { name: /^Move the web UI to port/ })
const panel = () => document.getElementById('moved')

/** A change of an input, as a user types it. */
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

/** Clicks "Move web UI…" with the focus on it first, as a keyboard user would. */
function clickSave() {
  save().focus()
  fireEvent.click(save())
}

/** Chooses All interfaces and opens the question with "Move web UI…". The
 * target the old tests typed is gone (66b BW.2), the argument is ignored. */
async function askFor() {
  // The page's effects from the commit that showed it run before the first
  // press, or a loaded run lets one take the press's state.
  await act(async () => {})
  fireEvent.click(await web.findByRole('radio', { name: en('bind-all') }))
  clickSave()
  await waitFor(() => expect(group(), 'the question opens').not.toBeNull())
}

/** Answers the question with Move. */
function clickMove() {
  const move = within(group()!).getByRole('button', {
    name: en('settings-web-move-confirm'),
  })
  move.focus()
  fireEvent.click(move)
}

/** Opens the question, answers Move and returns the panel's h1. */
async function movedTo(main: HTMLElement) {
  await askFor()
  clickMove()
  return within(main).findByRole('heading', {
    level: 1,
    name: en('settings-web-moved-title'),
  })
}

// 68 GQ.11: the gateway's section left this page for Settings > Gateway, so the
// page holds the Web UI's two fieldsets and the Instances range, named by
// legend.
test('57 WA.1 (68 GQ.11): the page holds no list, and its fieldsets are named by their legends: Listens on and Port of the Web UI, then the Instances Port range, with no gateway section', async () => {
  const { main } = await loaded()
  expect(main.querySelector('dl'), 'no list on the page').toBeNull()
  const labelOf = (f: Element) =>
    document
      .getElementById(f.getAttribute('aria-labelledby') ?? '')
      ?.textContent?.trim()
  expect(
    Array.from(main.querySelectorAll('fieldset')).map(labelOf),
    'the fieldsets by legend',
  ).toEqual([en('bind-legend'), en('settings-port'), en('settings-port-range')])
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.textContent?.trim()),
    'no gateway heading',
  ).not.toContain(en('settings-gateway-settings-title'))
})

test("57 WA.1: with the gateway not installed the page still holds three fieldsets (the Web UI's two, from 66b, and the range)", async () => {
  const { main } = await loaded({
    settings: webRow(
      {},
      { gateway: { installed: false, enabled: false, state: 'inactive' } },
    ),
  })
  expect(main.querySelectorAll('fieldset'), 'three fieldsets').toHaveLength(3)
})

test('57 WA.7: a 200 takes the nav, the Menu and the session bar away, the app not the page', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  expect(document.getElementById('nav'), 'no nav').toBeNull()
  expect(document.getElementById('menu-button'), 'no Menu').toBeNull()
  expect(
    screen.queryByRole('button', { name: en('session-sign-out') }),
    'no Sign out',
  ).toBeNull()
})

test('57 WA.7: main holds only the moved section, and its h1 has the focus', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  const h1 = await movedTo(main)
  expect(
    Array.from(main.children).map((c) => c.id),
    'only the panel',
  ).toEqual(['moved'])
  expect(
    document.getElementById('moved')?.getAttribute('aria-labelledby'),
  ).toBe('moved-heading')
  await waitFor(() => expect(document.activeElement, 'h1 focused').toBe(h1))
  expect(h1.getAttribute('tabindex')).toBe('-1')
})

test('57 WA.7: the link is the answer url, in the same tab, after the sentence that says where it goes', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const link = byId<HTMLAnchorElement>('moved-link')
  expect(link.getAttribute('href'), 'the answer url').toBe(MOVED_URL)
  expect(link.textContent?.trim()).toBe(MOVED_URL)
  expect(link.hasAttribute('target'), 'no target').toBe(false)
  expect(link.hasAttribute('rel'), 'no rel').toBe(false)
  const says = Array.from(byId('moved').querySelectorAll('p')).find(
    (p) => p.textContent?.trim() === en('settings-web-moved-text'),
  )
  expect(says, 'the sentence is there').toBeTruthy()
  expect(before(says!, link), 'the link after it').toBe(true)
})

test('57 WA.7: the banner stays, its name linking home', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const name = document.querySelector('header.banner a.app-name')
  expect(name?.getAttribute('href'), 'the banner name links home').toBe('#/')
})

test('57 WA.8: after the 200 no request is sent, not even after a hash change to another page and back', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  await quiet(bff)
  const sent = bff.calls.length
  navigate('#/')
  navigate(HASH)
  await quiet(bff)
  expect(bff.calls.length, 'no request after the 200').toBe(sent)
  expect(panel(), 'the panel stays on a hash change').not.toBeNull()
})

test.each([
  [
    '401 session-required',
    () => reply(401, { key: 'session-required', args: [] }),
  ],
  [
    '403 session-not-administrator',
    () => reply(403, { key: 'session-not-administrator', args: [] }),
  ],
  [
    '503 client-unavailable',
    () => reply(503, { key: 'client-unavailable', args: [] }),
  ],
  ['a network failure', () => Promise.reject(new TypeError('Failed to fetch'))],
])(
  '57 WA.8: a %s answering a request sent before the 200 changes nothing: no sign-in page, no alert, the panel and its focus stay',
  async (_name, late) => {
    let instanceReads = 0
    let resolveLate!: (r: Response) => void
    let rejectLate!: (e: unknown) => void
    const pending = new Promise<Response>((res, rej) => {
      resolveLate = res
      rejectLate = rej
    })
    const { bff, main } = await loaded({
      instances: () => {
        instanceReads += 1
        return instanceReads === 1 ? reply(200, []) : pending
      },
      settingsPut: () => reply(200, { url: MOVED_URL }),
    })
    // The overview's read goes out and is still waiting when the move lands.
    navigate('#/')
    await waitFor(() =>
      expect(instanceReads, 'the read is in flight').toBeGreaterThanOrEqual(2),
    )
    navigate(HASH)
    // The page mounts once the hashchange is processed and its read lands.
    await within(screen.getByRole('main')).findByRole('heading', {
      level: 2,
      name: en('settings-web-title'),
    })
    const h1 = await movedTo(main)
    Promise.resolve().then(late).then(resolveLate, rejectLate)
    await quiet(bff)
    expect(panel(), 'the panel stays').not.toBeNull()
    expect(
      screen.queryByRole('heading', { level: 1, name: en('signin-title') }),
      'no sign-in page',
    ).toBeNull()
    expect(screen.queryByRole('alert'), 'no alert').toBeNull()
    expect(document.activeElement, 'the focus stays on the h1').toBe(h1)
  },
)

test('57 WA.8: after the 200 the leave guard is off: no browser prompt and no leave dialog, whatever the other sections held', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  // 68 GQ.11 (GQ5a): the gateway's port input left this page; the Instances
  // range is the other section that can hold an unsaved change.
  fireEvent.click(byId<HTMLInputElement>('settings-range-box'))
  type(byId<HTMLInputElement>('settings-range-control'), '23630-23640')
  await movedTo(main)
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'no prompt').toBe(false)
  fireEvent.click(document.querySelector('header.banner a.app-name')!)
  expect(
    screen.queryByRole('dialog', { name: en('discard-title') }),
    'no leave dialog',
  ).toBeNull()
})

// ── WA.9: refusals and other failures ───────────────────────────────────

const table: Record<string, string> = strings

test('57 WA.10: en_US.json holds the reworded port texts, the one rule on every page', () => {
  expect(table['api-bff-port-in-use']).toBe(
    'The web UI listens on this port (Listen in the [Bff] section of bff.ini), and nothing else may share it on any address. Pick another port.',
  )
  expect(table['api-gateway-port-in-use']).toBe(
    'The gateway listens on this port (Listen in the [Gateway] section of gateway.ini), and nothing else may share it on any address. Pick another port.',
  )
  expect(table['settings-port-held-instance']).toBe(
    'The instance {0} listens on this port, and nothing else may share it on any address. Pick another port.',
  )
})

test('57 WA.10: settings-port-held-bff is gone from en_US.json', () => {
  expect(Object.keys(table), 'the retired key').not.toContain(
    'settings-port-held-bff',
  )
})

test('57 WA.10: en_US.json holds the keys of the Move web UI section (amended by 66b: the retired question, network and unchanged keys out, the Bind choice keys in)', () => {
  const keys = [
    'settings-web-save',
    'settings-web-move-bind-question',
    'settings-web-move-local',
    'settings-web-move-bind-network',
    'bind-public-web',
    'settings-web-bind-unchanged',
    'settings-web-moved-bind-command',
    'settings-web-move-unsaved',
    'settings-web-move-confirm',
    'settings-web-moving',
    'settings-web-moved-title',
    'settings-web-moved-text',
    'settings-web-moved-back',
    'settings-web-moved-command',
  ]
  expect(
    keys.filter((k) => !(k in table)),
    'missing keys',
  ).toEqual([])
})

// ── WA.11: keyboard and screen reader ───────────────────────────────────

test('57 WA.11: the moved panel has one tab stop in main, the link; the command is text, not a control', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const stops = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ).filter((el) => el.tabIndex >= 0)
  expect(stops).toEqual([byId('moved-link')])
  expect(byId('moved-command').tabIndex, 'not focusable').toBe(-1)
})

// ── WA.12 classes and the review fixes (D1, D2, S1, S2) ─────────────────

test('57 WA.12 (review D2): the moved panel is a section with the class signin-panel', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const section = byId('moved')
  expect(section.tagName, 'a section').toBe('SECTION')
  expect(section.classList.contains('signin-panel'), 'signin-panel').toBe(true)
})

test('57 WA.12 (review D2): the moved command is a code element with the class mono', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  expect(byId('moved-command').classList.contains('mono'), 'mono').toBe(true)
})

test('57 WA.7 (review): the moved link sits in a paragraph of its own, not inline in the sentence before the way back', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const link = byId<HTMLAnchorElement>('moved-link')
  const own = link.parentElement!
  expect(own.tagName, 'a paragraph').toBe('P')
  expect(own.textContent?.trim(), 'the paragraph holds only the link').toBe(
    MOVED_URL,
  )
  const says = Array.from(byId('moved').querySelectorAll('p')).find(
    (p) => p.textContent?.trim() === en('settings-web-moved-text'),
  )
  expect(says?.contains(link), 'not inside the sentence').toBe(false)
})

test.each(['javascript:alert(1)', 'data:text/html,<p>x</p>', '//example.org/'])(
  '57 WA.7 (review S1): a 200 url %j is not rendered as a link, and the panel still shows',
  async (url) => {
    // The question names a url here, so a link could only come from the answer:
    // the 200's url is not a link whatever the question named.
    const { main } = await loaded({
      settingsPut: () => reply(200, { url }),
    })
    await movedTo(main)
    expect(document.getElementById('moved-link'), 'no link').toBeNull()
    expect(
      within(byId('moved')).queryAllByRole('link'),
      'no link in the panel',
    ).toHaveLength(0)
    expect(byId('moved-heading').textContent?.trim()).toBe(
      en('settings-web-moved-title'),
    )
  },
)

// ── 64 LO.8 and LO.9, LO2b: the confirm's and the panel's command, amended by 66b ──

const LOCAL_SENTENCE =
  'This browser is not on the server machine, and on localhost the web UI answers only there. Only a shell on the server can move it back:'
// The way back of a row saved as `localhost, eno1` (66b BW.3: the saved bind
// written without spaces, a shell word, and the saved port).
const LOCAL_COMMAND = en(
  'settings-web-moved-bind-command',
  'localhost,eno1',
  '23601',
)

/** The Notice the local warning is: the deepest element of the group that holds
 * the sentence and a code element (no class is relied on). */
function localNotice(): HTMLElement {
  const all = Array.from(group()!.querySelectorAll<HTMLElement>('*'))
  const hit = all.filter(
    (el) =>
      el.textContent?.includes(LOCAL_SENTENCE) === true &&
      el.querySelector('code') !== null,
  )
  if (hit.length === 0) throw new Error('no local Notice in the group')
  return hit[hit.length - 1]!
}

/** Opens the question for localhost alone from a remote page, the saved choice
 * being localhost and eno1: the local Notice shows. */
async function askLocal() {
  await loaded({ settings: webRow({ bind: 'localhost, eno1' }) })
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await waitFor(() => expect(group(), 'the question opens').not.toBeNull())
}

/** The command's words are spans of their own, split by plain spaces, and the
 * text is the one the string gives (64 LO.8). */
function expectCommandWords(command: HTMLElement, full: string) {
  const words = Array.from(command.querySelectorAll('span.command-word'))
  expect(
    words.map((w) => w.textContent),
    'pai, node, set, web-listen',
  ).toEqual(['pai', 'node', 'set', 'web-listen'])
  for (const w of words)
    expect(w.className, 'the one class').toBe('command-word')
  for (const w of words.slice(0, -1))
    expect(w.nextSibling?.textContent, 'a plain space after').toBe(' ')
  expect(command.textContent, 'the text unchanged').toBe(full)
}

/** The confirm's local Notice split as LO2b asks: the element holding the
 * sentence alone, and the element holding the command text. */
function localParts(p: HTMLElement) {
  const all = Array.from(p.querySelectorAll<HTMLElement>('*'))
  const sentence = all.find((el) => el.textContent?.trim() === LOCAL_SENTENCE)
  const command = all.find(
    (el) =>
      el.textContent?.trim() === LOCAL_COMMAND &&
      !(sentence !== undefined && sentence.contains(el)),
  )
  return { sentence: sentence ?? null, command: command ?? null }
}

test('64 LO.9 (amended by 64 LO2b.3 and 66b BW.3): the local Notice starts with its sentence, and the command is in the Notice but outside the sentence', async () => {
  await askLocal()
  const p = localNotice()
  expect(p.textContent?.startsWith(LOCAL_SENTENCE), 'the sentence first').toBe(
    true,
  )
  const { command } = localParts(p)
  expect(command?.textContent, 'the command text').toBe(LOCAL_COMMAND)
})

test('64 LO2b.1 (amended by 66b BW.3): with only the network Notice showing, the confirm has no command block at all', async () => {
  await loaded({
    settings: webRow({ bind: 'localhost' }),
    interfaces: () => reply(200, PRIVATE_ONLY),
  })
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await waitFor(() => expect(group()).not.toBeNull())
  expect(group()!.textContent, 'the network Notice shows').toContain(
    en('settings-web-move-bind-network', 'localhost, eno1'),
  )
  expect(
    group()!.querySelectorAll('span.command-word').length,
    'no command words in the confirm',
  ).toBe(0)
})

test('64 LO2b.2 (amended by 66b): the sentence holds the sentence alone: no code and no command word inside its element', async () => {
  await askLocal()
  const { sentence } = localParts(localNotice())
  expect(sentence, 'the sentence element').not.toBeNull()
  expect(
    sentence!.querySelector('code, .command-word'),
    'no command inside',
  ).toBeNull()
})

test('64 LO2b.3 (amended by 66b): the command is in the Notice and not inside the sentence element, and the sentence is not inside the command', async () => {
  await askLocal()
  const p = localNotice()
  const { sentence, command } = localParts(p)
  expect(sentence, 'the sentence element').not.toBeNull()
  expect(command, 'the command element').not.toBeNull()
  expect(p.contains(command!), 'the command inside the Notice').toBe(true)
  expect(sentence!.contains(command!), 'the command outside the sentence').toBe(
    false,
  )
  expect(command!.contains(sentence!), 'the sentence outside the command').toBe(
    false,
  )
})

test('64 LO2b.4 (amended by 66b): the confirm command after the split still holds pai, node, set and web-listen in spans of their own', async () => {
  await askLocal()
  const { command } = localParts(localNotice())
  expectCommandWords(command!, LOCAL_COMMAND)
})

test('64 LO.8 (amended by 66b BW.4): the moved command holds pai, node, set and web-listen in spans of their own, split by plain spaces, with its text unchanged', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main)
  const command = byId('moved-command')
  expect(command.classList.contains('moved-wrap'), 'moved-wrap stays').toBe(
    true,
  )
  expectCommandWords(
    command,
    en('settings-web-moved-bind-command', 'localhost', '23601'),
  )
})

test('64 LO.8 (amended by 66b): the confirm command has the same words (its code.mono is rendered as the panel command)', async () => {
  await askLocal()
  const code = localNotice().querySelector('code.mono') as HTMLElement
  expect(code, 'the code element').not.toBeNull()
  expectCommandWords(code, LOCAL_COMMAND)
})
