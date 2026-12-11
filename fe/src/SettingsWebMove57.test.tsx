// fe/src/SettingsWebMove57.test.tsx
// Brief 57 (fe/briefs/57-web-address-save.md), slice NS5d: the Network page's
// Web UI address saved as a Section save whose "Move web UI…" asks first, and
// after a 200 the app shows one terminal panel with the new address. "57 WA.n"
// is the brief's criterion n. WA.12's classes are pinned at the end; its pixels
// (widths, spacing, centring) are the UX check's: jsdom draws no boxes (report).
import {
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
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/network'
const GET = '/api/settings'
const PUT_WEB = '/api/settings/web.listen'

/** The defaults each row carries, as the bff answers them (NS5c: the web UI's
 * default is 127.0.0.1:23601). */
const DEFAULTS: Record<string, string> = {
  'web.listen': '127.0.0.1:23601',
  'gateway.listen': '127.0.0.1:23600',
  'node.engine-ports': '23620-23699',
  'node.models-dir': '/var/lib/private-ai/models',
}

/** The fixture with each row's `default`, and the rows named in `over` changed. */
function withRows(
  over: Record<string, Record<string, unknown>> = {},
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  const settings: Record<string, Record<string, unknown>> = {}
  for (const [id, row] of Object.entries(SETTINGS.settings))
    settings[id] = { ...row, default: DEFAULTS[id], ...over[id] }
  return { ...SETTINGS, settings, ...extra }
}

/** The page's read with the web UI's row changed: unticked at `value`. */
function webRow(
  over: Record<string, unknown> = {},
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return withRows(
    {
      'web.listen': {
        value: '0.0.0.0:23601',
        effective: '0.0.0.0:23601',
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

/** The Web UI section's field: the fieldset after its heading. */
function fieldOf(main: HTMLElement): HTMLElement {
  const s = sections(main).find(
    (x) => x.h2.textContent?.trim() === en('settings-web-title'),
  )
  const field = s?.after.find((e) => e.tagName === 'FIELDSET')
  if (!field) throw new Error('no Web UI field')
  return field as HTMLElement
}

/** The element of a field by its id; a missing one fails by name. */
function byId<T extends HTMLElement>(id: string): T {
  const el = document.getElementById(id)
  if (el === null) throw new Error(`no element #${id}`)
  return el as T
}

const box = () => byId<HTMLInputElement>('settings-web-box')
const text = () => byId<HTMLInputElement>('settings-web-control')
const save = () => byId<HTMLButtonElement>('settings-web-save')
const group = () => document.getElementById('settings-web-confirm')
const confirmMove = () =>
  within(byId('settings-web-confirm')).getByRole('button', {
    name: en('settings-web-move-confirm'),
  })
const cancel = () => byId<HTMLButtonElement>('settings-web-cancel')
const notice = (which: 'local' | 'network' | 'unsaved') =>
  document.getElementById(`settings-web-confirm-${which}`)
const panel = () => document.getElementById('moved')
const statusOf = (main: HTMLElement) =>
  within(fieldOf(main)).getByRole('status')

/** A change of an input, as a user types it. */
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

/** Clicks "Move web UI…" with the focus on it first, as a keyboard user would. */
function clickSave() {
  save().focus()
  fireEvent.click(save())
}

/** Types the target and opens the question with "Move web UI…". */
async function askFor(target: string) {
  type(text(), target)
  clickSave()
  await waitFor(() => expect(group(), 'the question opens').not.toBeNull())
}

/** Answers the question with Move. */
function clickMove() {
  confirmMove().focus()
  fireEvent.click(confirmMove())
}

const puts = (bff: { to: (m: string, p: string) => { body: unknown }[] }) =>
  bff.to('PUT', PUT_WEB)

/** The question's text, as the group names itself. */
const questionText = () =>
  document.getElementById('settings-web-confirm-question')?.textContent?.trim()

/** Opens the question for `target`, answers Move and returns the panel's h1. */
async function movedTo(main: HTMLElement, target: string) {
  await askFor(target)
  clickMove()
  return within(main).findByRole('heading', {
    level: 1,
    name: en('settings-web-moved-title'),
  })
}

// ── WA.1: the section as loaded ─────────────────────────────────────────

test('57 WA.1: the Web UI section holds one fieldset named Address: a checkbox named default, then a mono text input', async () => {
  const { main } = await loaded()
  const field = fieldOf(main)
  expect(field.tagName, 'a fieldset').toBe('FIELDSET')
  expect(field.querySelector('legend')?.textContent?.trim()).toBe(
    en('settings-address'),
  )
  const checkbox = within(field).getByRole('checkbox', {
    name: en('field-default'),
  })
  const input = within(field).getByRole('textbox', {
    name: en('settings-address'),
  })
  expect(input.classList.contains('mono'), 'mono').toBe(true)
  expect(before(checkbox, input), 'the box before the input').toBe(true)
  expect((input as HTMLInputElement).value, 'the value as sent').toBe(
    '0.0.0.0:23601',
  )
  expect(box().checked, 'unticked: the value is not the default').toBe(false)
})

test('57 WA.1: a row with value null ticks the box and disables the input showing the default 127.0.0.1:23601', async () => {
  const { main } = await loaded({
    settings: webRow({ value: null, effective: '127.0.0.1:23601' }),
  })
  expect(fieldOf(main), 'the field is there').toBeTruthy()
  expect(box().checked, 'ticked').toBe(true)
  expect(text().disabled, 'input disabled').toBe(true)
  expect(text().value, 'shows the default').toBe('127.0.0.1:23601')
})

test('57 WA.1: the button reads Move web UI…, follows the input, and an empty status sits after it', async () => {
  const { main } = await loaded()
  const field = fieldOf(main)
  expect(save().textContent?.trim(), 'the button text').toBe(
    en('settings-web-save'),
  )
  expect(before(text(), save()), 'the button after the input').toBe(true)
  expect(before(save(), statusOf(main)), 'the status after the button').toBe(
    true,
  )
  expect(statusOf(main).textContent, 'the status is empty').toBe('')
  expect(within(field).getByRole('status')).toBeTruthy()
})

// 66a (brief 66 BC.1): the Gateway holds two fieldsets, its Bind choice and its
// Port, so the page is named by legend, not counted.
test('57 WA.1 (66a BC.1): the page holds no list, and its fieldsets are named by their legends: Address, then Listens on and Port of the Gateway, then the Instances Port range', async () => {
  const { main } = await loaded()
  expect(main.querySelector('dl'), 'no list on the page').toBeNull()
  const labelOf = (f: Element) =>
    document
      .getElementById(f.getAttribute('aria-labelledby') ?? '')
      ?.textContent?.trim()
  expect(
    Array.from(main.querySelectorAll('fieldset')).map(labelOf),
    'the fieldsets by legend',
  ).toEqual([
    en('settings-address'),
    en('bind-legend'),
    en('settings-port'),
    en('settings-port-range'),
  ])
})

test('57 WA.1: with the gateway not installed the page holds two fieldsets', async () => {
  const { main } = await loaded({
    settings: webRow(
      {},
      { gateway: { installed: false, enabled: false, state: 'inactive' } },
    ),
  })
  expect(main.querySelectorAll('fieldset'), 'two fieldsets').toHaveLength(2)
})

test('57 WA.1 (NS4c.3 applies): clean, the button is aria-disabled and a click sends nothing; an edit makes it enabled', async () => {
  const { bff, main } = await loaded()
  expect(save().getAttribute('aria-disabled'), 'clean').toBe('true')
  clickSave()
  await quiet(bff)
  expect(group(), 'no question when clean').toBeNull()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  type(text(), '0.0.0.0:23611')
  expect(save().getAttribute('aria-disabled'), 'dirty').toBeNull()
  expect(main).toBeTruthy()
})

test('57 WA.1 (NS4c.3 applies): a dirty Web UI section arms the browser leave prompt; clean again it does not', async () => {
  await loaded()
  type(text(), '0.0.0.0:23611')
  const armed = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(armed)
  expect(armed.defaultPrevented, 'dirty: prevented').toBe(true)
  type(text(), '0.0.0.0:23601')
  const clean = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(clean)
  expect(clean.defaultPrevented, 'clean again: not prevented').toBe(false)
})

// ── WA.2: the confirm opens ─────────────────────────────────────────────

test('57 WA.2: Move web UI… on a dirty section sends nothing and opens the group right after the button', async () => {
  const { bff } = await loaded()
  await askFor('0.0.0.0:23611')
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
  const g = group()!
  expect(g.getAttribute('role'), 'a group').toBe('group')
  expect(g.getAttribute('aria-labelledby'), 'named by the question').toBe(
    'settings-web-confirm-question',
  )
  expect(before(save(), g), 'after the button').toBe(true)
  expect(questionText(), 'the question names the url').toBe(
    en(
      'settings-web-move-question',
      '0.0.0.0:23611',
      'http://aorus.lan:23611/',
    ),
  )
})

test('57 WA.2: the focus moves to Cancel when the group opens', async () => {
  await loaded()
  await askFor('0.0.0.0:23611')
  await waitFor(() =>
    expect(document.activeElement, 'Cancel has the focus').toBe(cancel()),
  )
})

test('57 WA.2: Cancel closes the group, sends nothing, and puts the focus on Move web UI…', async () => {
  const { bff } = await loaded()
  await askFor('0.0.0.0:23611')
  fireEvent.click(cancel())
  expect(group(), 'closed').toBeNull()
  await waitFor(() =>
    expect(document.activeElement, 'focus on the button').toBe(save()),
  )
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('57 WA.2: Escape anywhere in the group closes it, with the focus on Move web UI…, and sends nothing', async () => {
  const { bff } = await loaded()
  await askFor('0.0.0.0:23611')
  fireEvent.keyDown(confirmMove(), { key: 'Escape', code: 'Escape' })
  expect(group(), 'closed').toBeNull()
  await waitFor(() =>
    expect(document.activeElement, 'focus on the button').toBe(save()),
  )
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('57 WA.2: an edit of the box or the input closes an open group silently, without moving the focus to Move web UI…', async () => {
  const { bff } = await loaded()
  await askFor('0.0.0.0:23611')
  type(text(), '0.0.0.0:23612')
  expect(group(), 'closed by the edit').toBeNull()
  expect(document.activeElement, 'no focus move to the button').not.toBe(save())
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('57 WA.2: a second click on Move web UI… while the group is open leaves one group and sends nothing', async () => {
  const { bff } = await loaded()
  await askFor('0.0.0.0:23611')
  fireEvent.click(save())
  expect(document.querySelectorAll('#settings-web-confirm')).toHaveLength(1)
  expect(group(), 'still open').not.toBeNull()
  await quiet(bff)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('57 WA.2: the group is described by the Notices shown, and nothing else', async () => {
  await loaded({ settings: webRow({ effective: '127.0.0.1:23601' }) })
  await askFor('0.0.0.0:23611')
  expect(group()!.getAttribute('aria-describedby')?.split(' ')).toEqual([
    'settings-web-confirm-network',
  ])
})

test('57 WA.2: Move is the primary button and Cancel the secondary one; neither is danger', async () => {
  await loaded()
  await askFor('0.0.0.0:23611')
  expect(confirmMove().classList.contains('primary'), 'primary').toBe(true)
  expect(confirmMove().classList.contains('danger'), 'not danger').toBe(false)
  expect(cancel().classList.contains('secondary'), 'secondary').toBe(true)
})

test.each(['', '   '])(
  '57 WA.2 (NS4c.4): unticked with the text %j, Move web UI… sends nothing, shows settings-error-empty under the field and opens no group',
  async (value) => {
    const { bff, main } = await loaded()
    type(text(), value)
    clickSave()
    expect(group(), 'no group').toBeNull()
    expect(
      within(fieldOf(main)).getByText(en('settings-error-empty')),
      'the words under the field',
    ).toBeTruthy()
    expect(text().getAttribute('aria-invalid')).toBe('true')
    await quiet(bff)
    expect(puts(bff), 'nothing sent').toHaveLength(0)
  },
)

// ── WA.3: the question names the url ────────────────────────────────────

test.each([
  ['0.0.0.0:23611', 'aorus.lan', 'http://aorus.lan:23611/'],
  ['192.168.1.5:23611', 'aorus.lan', 'http://192.168.1.5:23611/'],
  ['127.0.0.1:23611', 'aorus.lan', 'http://127.0.0.1:23611/'],
  ['127.0.0.2:23611', 'aorus.lan', 'http://127.0.0.2:23611/'],
  ['[::1]:23611', 'aorus.lan', 'http://[::1]:23611/'],
  ['[::]:23611', '[fe80::1]', 'http://[fe80::1]:23611/'],
])(
  '57 WA.3: target %s seen from host %s, the question names %s',
  async (target, host, url) => {
    fromHost(host)
    await loaded()
    await askFor(target)
    expect(questionText()).toBe(en('settings-web-move-question', target, url))
  },
)

test('57 WA.3: ticked with the default, the question names 127.0.0.1:23601 and its url', async () => {
  const { bff } = await loaded({ settings: webRow({ value: '0.0.0.0:23601' }) })
  fireEvent.click(box())
  clickSave()
  await waitFor(() => expect(group()).not.toBeNull())
  expect(questionText()).toBe(
    en(
      'settings-web-move-question',
      '127.0.0.1:23601',
      'http://127.0.0.1:23601/',
    ),
  )
  await quiet(bff)
  expect(puts(bff)).toHaveLength(0)
})

test('57 WA.3: an address the page cannot read gets the plain question and no Notice but the unsaved one', async () => {
  await loaded()
  await askFor('not-an-address')
  expect(questionText()).toBe(en('settings-web-move-question-plain'))
  expect(notice('local'), 'no local Notice').toBeNull()
  expect(notice('network'), 'no network Notice').toBeNull()
})

// ── WA.4: the warnings ──────────────────────────────────────────────────

test('57 WA.4 (amended by 64 LO.9): a loopback target seen from a remote page shows the local Notice with the row effective, read whole as before', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  // 64 LO.9: the sentence, a space, then the command as the code's text.
  expect(notice('local')?.textContent?.trim()).toBe(
    `${en('settings-web-move-local', '127.0.0.1:23611')} ${en('settings-web-moved-command', '0.0.0.0:23601')}`,
  )
})

test.each([
  ['127.0.0.1', '127.0.0.1:23611'],
  ['localhost', '127.0.0.1:23611'],
  ['[::1]', '[::1]:23611'],
])(
  '57 WA.4: the local Notice never shows from a loopback page (%s) for %s',
  async (host, target) => {
    fromHost(host)
    await loaded({ settings: webRow({ effective: '127.0.0.1:23601' }) })
    await askFor(target)
    expect(notice('local'), 'no local Notice').toBeNull()
  },
)

test('57 WA.4: a non-loopback target never shows the local Notice', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('0.0.0.0:23611')
  expect(notice('local'), 'no local Notice').toBeNull()
})

test.each(['0.0.0.0:23611', '192.168.1.5:23611'])(
  '57 WA.4: a target %s when the row effective is loopback shows the network Notice',
  async (target) => {
    await loaded({ settings: webRow({ effective: '127.0.0.1:23601' }) })
    await askFor(target)
    expect(notice('network')?.textContent?.trim()).toBe(
      en('settings-web-move-network', target),
    )
  },
)

test('57 WA.4: none of the three Notices when the effective is not loopback, the page is loopback and the sections are clean', async () => {
  fromHost('127.0.0.1')
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('0.0.0.0:23611')
  expect(notice('local'), 'no local').toBeNull()
  expect(notice('network'), 'no network').toBeNull()
  expect(notice('unsaved'), 'no unsaved').toBeNull()
})

test('57 WA.4: the unsaved Notice shows while the Gateway is dirty, and goes when it is clean again', async () => {
  const { main } = await loaded()
  await askFor('0.0.0.0:23611')
  expect(notice('unsaved'), 'clean: none').toBeNull()
  const gateway = byId<HTMLInputElement>('settings-gateway-port-control')
  type(gateway, '23605')
  await waitFor(() => expect(notice('unsaved'), 'dirty: shown').not.toBeNull())
  expect(notice('unsaved')?.textContent?.trim()).toBe(
    en('settings-web-move-unsaved'),
  )
  type(gateway, '23600')
  await waitFor(() => expect(notice('unsaved'), 'clean: gone').toBeNull())
  expect(main).toBeTruthy()
})

// ── WA.5: the request ───────────────────────────────────────────────────

test('57 WA.5: Move sends one PUT of the trimmed text with the base as expected, as JSON', async () => {
  let headers: HeadersInit | undefined
  const { bff } = await loaded({
    settingsPut: (init) => {
      headers = init?.headers
      return reply(204)
    },
  })
  await askFor('  0.0.0.0:23611 ')
  clickMove()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await quiet(bff)
  expect(puts(bff), 'one PUT').toHaveLength(1)
  expect(puts(bff)[0]!.body).toEqual({
    value: '0.0.0.0:23611',
    expected: '0.0.0.0:23601',
  })
  expect(new Headers(headers).get('Content-Type')).toBe('application/json')
})

test('57 WA.5: a ticked box sends the empty string as value', async () => {
  const { bff } = await loaded({ settingsPut: () => reply(204) })
  fireEvent.click(box())
  clickSave()
  await waitFor(() => expect(group()).not.toBeNull())
  clickMove()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({ value: '', expected: '0.0.0.0:23601' })
})

test('57 WA.5: while the write runs the status says Moving, Move, Cancel and the button are aria-disabled, Escape does nothing and the group stays, and an edit does not close it', async () => {
  const pending = held()
  const { bff, main } = await loaded({ settingsPut: pending.answer })
  await askFor('0.0.0.0:23611')
  clickMove()
  await waitFor(() =>
    expect(statusOf(main).textContent, 'the status').toBe(
      en('settings-web-moving'),
    ),
  )
  for (const el of [confirmMove(), cancel(), save()])
    expect(el.getAttribute('aria-disabled'), el.id || 'button').toBe('true')
  fireEvent.keyDown(confirmMove(), { key: 'Escape', code: 'Escape' })
  expect(group(), 'Escape does nothing').not.toBeNull()
  type(text(), '0.0.0.0:23612')
  expect(group(), 'an edit does not close it').not.toBeNull()
  clickMove()
  await quiet(bff)
  expect(puts(bff), 'one PUT only').toHaveLength(1)
})

test('57 WA.5: Enter in the input does not open the question or send the write', async () => {
  const { bff } = await loaded()
  type(text(), '0.0.0.0:23611')
  fireEvent.keyDown(text(), { key: 'Enter', code: 'Enter' })
  await quiet(bff)
  expect(group(), 'no question').toBeNull()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('57 WA.5: a write unanswered for 120 s shows request-failed in the section alert', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const pending = held()
  const { main } = await loaded({ settingsPut: pending.answer })
  await askFor('0.0.0.0:23611')
  clickMove()
  await vi.advanceTimersByTimeAsync(120_000)
  expect(
    await within(fieldOf(main)).findByText(en('request-failed')),
  ).toBeTruthy()
})

// ── WA.6: a 204 changed nothing ─────────────────────────────────────────

test('57 WA.6: a 204 closes the group with no panel, and the status says the web UI already listens there, with the fresh effective', async () => {
  let reads = 0
  const { bff, main } = await loaded({
    settings: () => {
      reads += 1
      return reply(
        200,
        webRow({ effective: reads === 1 ? '0.0.0.0:23600' : '0.0.0.0:23601' }),
      )
    },
    settingsPut: () => reply(204),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  await waitFor(() =>
    expect(statusOf(main).textContent, 'the status').toBe(
      en('settings-web-unchanged', '0.0.0.0:23601'),
    ),
  )
  expect(group(), 'the group closed').toBeNull()
  expect(panel(), 'no panel').toBeNull()
  expect(bff.to('GET', GET), 'read once more').toHaveLength(2)
})

test('57 WA.6: after a 204 the focus goes to Move web UI…, and the sent value is the base, so the section is clean', async () => {
  const { main } = await loaded({ settingsPut: () => reply(204) })
  await askFor('0.0.0.0:23611')
  clickMove()
  await waitFor(() =>
    expect(document.activeElement, 'focus on the button').toBe(save()),
  )
  expect(save().getAttribute('aria-disabled'), 'clean').toBe('true')
  expect(main).toBeTruthy()
})

test('57 WA.6: when the read after a 204 fails the status says Saved', async () => {
  let reads = 0
  const { main } = await loaded({
    settings: () => {
      reads += 1
      if (reads > 1) return Promise.reject(new TypeError('Failed to fetch'))
      return reply(200, webRow())
    },
    settingsPut: () => reply(204),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  await waitFor(() =>
    expect(statusOf(main).textContent, 'the status').toBe(en('save-saved')),
  )
})

// ── WA.7: a 200 is the panel ────────────────────────────────────────────

test('57 WA.7: a 200 takes the nav, the Menu and the session bar away, the app not the page', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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
  const h1 = await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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

test('57 WA.7: the command is pai node set web-listen with the effective the page last read, in code', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  const command = byId('moved-command')
  expect(command.tagName, 'a code element').toBe('CODE')
  expect(command.textContent?.trim()).toBe(
    en('settings-web-moved-command', '0.0.0.0:23601'),
  )
  expect(command.textContent).toContain('pai node set web-listen 0.0.0.0:23601')
})

test('57 WA.7: the banner stays, its name linking home', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  const name = document.querySelector('header.banner a.app-name')
  expect(name?.getAttribute('href'), 'the banner name links home').toBe('#/')
})

test('57 WA.7: a 200 without a string url takes the url the question named', async () => {
  const { main } = await loaded({ settingsPut: () => reply(200, {}) })
  await movedTo(main, '0.0.0.0:23611')
  expect(byId<HTMLAnchorElement>('moved-link').getAttribute('href')).toBe(
    'http://aorus.lan:23611/',
  )
})

test('57 WA.7: a 200 with no url and a target the page cannot read leaves the link out and shows the rest', async () => {
  const { main } = await loaded({ settingsPut: () => reply(200, {}) })
  await movedTo(main, 'not-an-address')
  expect(document.getElementById('moved-link'), 'no link').toBeNull()
  expect(byId('moved-heading').textContent?.trim()).toBe(
    en('settings-web-moved-title'),
  )
  expect(byId('moved-command').textContent?.trim()).toBe(
    en('settings-web-moved-command', '0.0.0.0:23601'),
  )
})

// ── WA.8: silence after the move ────────────────────────────────────────

test('57 WA.8: after the 200 no request is sent, not even after a hash change to another page and back', async () => {
  const { bff, main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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
    await waitFor(() => expect(instanceReads, 'the read is in flight').toBe(2))
    navigate(HASH)
    // The page mounts once the hashchange is processed and its read lands.
    await within(screen.getByRole('main')).findByRole('heading', {
      level: 2,
      name: en('settings-web-title'),
    })
    const h1 = await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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
  type(byId<HTMLInputElement>('settings-gateway-port-control'), '23605')
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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

const REFUSALS: Array<[string, string[], string]> = [
  ['gateway-port-in-use', [], en('api-gateway-port-in-use')],
  ['bff-port-in-use', [], en('api-bff-port-in-use')],
  ['address-in-use', ['Edge'], en('settings-port-held-instance', 'Edge')],
  ['node-listen-invalid', ['bogus'], en('api-node-listen-invalid', 'bogus')],
  [
    'node-port-in-engine-range',
    ['23650', '23620-23699'],
    en('api-node-port-in-engine-range', '23650', '23620-23699'),
  ],
  [
    'node-listen-unavailable',
    ['10.1.2.3:23605'],
    en('api-node-listen-unavailable', '10.1.2.3:23605'),
  ],
  ['something-new', ['x'], en('api-other', 'something-new')],
]

test.each(REFUSALS)(
  '57 WA.9: a 422 %s with args %j is shown under the Web UI field, the group closed first, the focus on the input',
  async (key, args, expected) => {
    const { main } = await loaded({
      settingsPut: () => reply(422, { key, args, field: 'something' }),
    })
    await askFor('0.0.0.0:23611')
    clickMove()
    const alert = await within(fieldOf(main)).findByRole('alert')
    expect(alert.id, 'the field error id').toBe('settings-web-error')
    expect(alert.textContent?.trim()).toBe(expected)
    expect(text().getAttribute('aria-invalid')).toBe('true')
    expect(text().getAttribute('aria-describedby')?.split(' ')).toContain(
      alert.id,
    )
    expect(group(), 'the group closed first').toBeNull()
    await waitFor(() =>
      expect(document.activeElement, 'focus moved').toBe(text()),
    )
  },
)

test('57 WA.9: a 409 rebases the field on the fresh line, shows the clash line and Use this value, and the focus goes to the box', async () => {
  let reads = 0
  const { main } = await loaded({
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? webRow()
          : webRow({ value: '10.9.8.7:23601', effective: '10.9.8.7:23601' }),
      )
    },
    settingsPut: () =>
      reply(409, { key: 'settings-changed-elsewhere', args: [] }),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  const clash = await waitFor(() => byId('settings-web-elsewhere'))
  expect(clash.textContent, 'the fresh value').toContain('10.9.8.7:23601')
  expect(
    within(fieldOf(main)).getByRole('button', {
      name: en('field-use-elsewhere-for', en('settings-address')),
    }),
  ).toBeTruthy()
  expect(group(), 'the group closed').toBeNull()
  expect(
    within(main).getByText(en('settings-rebased')),
    'the rebased words, not an error',
  ).toBeTruthy()
  await waitFor(() =>
    expect(document.activeElement, 'focus on the box').toBe(box()),
  )
  expect(text().value, 'the typed value kept').toBe('0.0.0.0:23611')
})

const FAILURES: Array<[number, string, string, boolean]> = [
  [503, 'client-unavailable', en('api-client-unavailable'), false],
  [504, 'client-timeout', en('write-timeout'), true],
  [502, 'client-service-failed', en('request-failed'), false],
  [500, 'client-other', en('request-failed'), false],
]

test.each(FAILURES)(
  '57 WA.9: a write answered %i %s shows its text in the section alert, closes the group first, keeps the typed value; reads again: %s',
  async (status, key, expected, reread) => {
    const { bff, main } = await loaded({
      settingsPut: () => reply(status, { key, args: [] }),
    })
    await askFor('0.0.0.0:23611')
    clickMove()
    const alert = await within(fieldOf(main)).findByText(expected)
    expect(alert.getAttribute('role'), 'the alert').toBe('alert')
    expect(group(), 'the group closed first').toBeNull()
    await quiet(bff)
    expect(bff.to('GET', GET), 'the read again').toHaveLength(reread ? 2 : 1)
    expect(text().value, 'the typed value kept').toBe('0.0.0.0:23611')
  },
)

test('57 WA.9: a network failure shows request-failed in the section alert and closes the group', async () => {
  const { main } = await loaded({
    settingsPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  expect(
    await within(fieldOf(main)).findByText(en('request-failed')),
  ).toBeTruthy()
  expect(group()).toBeNull()
})

test('57 WA.9: a 401 shows session-ended-retry and a Sign in after it, the typed value kept, the group closed', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(401, { key: 'session-required', args: [] }),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  const field = fieldOf(main)
  const alert = await within(field).findByText(en('session-ended-retry'))
  const signIn = within(field).getByRole('button', {
    name: en('session-sign-in'),
  })
  expect(before(alert, signIn), 'Sign in after the alert').toBe(true)
  expect(group()).toBeNull()
  expect(text().value).toBe('0.0.0.0:23611')
})

test('57 WA.9: a 403 ends the session: the sign-in page answers in place of the Network page', async () => {
  const { main } = await loaded({
    settingsPut: () =>
      reply(403, { key: 'session-not-administrator', args: [] }),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  await screen.findByRole('heading', { level: 1, name: en('signin-title') })
  expect(
    within(main).queryByRole('button', { name: en('settings-web-save') }),
  ).toBeNull()
})

test('57 WA.9: after a failure Move web UI… opens the question again on the next click', async () => {
  await loaded({
    settingsPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await askFor('0.0.0.0:23611')
  clickMove()
  await waitFor(() => expect(group()).toBeNull())
  clickSave()
  await waitFor(() => expect(group(), 'the question again').not.toBeNull())
})

// ── WA.10: the reworded texts ───────────────────────────────────────────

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

test('57 WA.10: en_US.json holds the keys of the Move web UI section', () => {
  const keys = [
    'settings-web-save',
    'settings-web-move-question',
    'settings-web-move-question-plain',
    'settings-web-move-local',
    'settings-web-move-network',
    'settings-web-move-unsaved',
    'settings-web-move-confirm',
    'settings-web-moving',
    'settings-web-unchanged',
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

test('57 WA.11: the section tab order is the box, the input, then Move web UI…; nothing else takes focus', async () => {
  const { main } = await loaded()
  const stops = Array.from(
    fieldOf(main).querySelectorAll<HTMLElement>('input, button, a[href]'),
  ).filter((el) => !(el as HTMLInputElement).disabled)
  expect(stops, 'box, input, button').toEqual([box(), text(), save()])
  expect(main).toBeTruthy()
})

test('57 WA.11: in the group the tab order is Move, then Cancel; Cancel is named Cancel and is a button', async () => {
  await loaded()
  await askFor('0.0.0.0:23611')
  const stops = Array.from(
    byId('settings-web-confirm').querySelectorAll<HTMLElement>('button'),
  )
  expect(stops, 'Move, then Cancel').toEqual([confirmMove(), cancel()])
  expect(cancel().textContent?.trim(), 'the name').toBe(en('confirm-cancel'))
  expect(
    within(byId('settings-web-confirm')).getByRole('button', {
      name: en('confirm-cancel'),
    }),
  ).toBe(cancel())
})

test('57 WA.11: the moved panel has one tab stop in main, the link; the command is text, not a control', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  const stops = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, [tabindex]',
    ),
  ).filter((el) => el.tabIndex >= 0)
  expect(stops).toEqual([byId('moved-link')])
  expect(byId('moved-command').tabIndex, 'not focusable').toBe(-1)
})

// ── WA.12 classes and the review fixes (D1, D2, S1, S2) ─────────────────

test('57 WA.12 (review D1): the confirm group has the class confirm-group', async () => {
  await loaded()
  await askFor('0.0.0.0:23611')
  expect(byId('settings-web-confirm').classList.contains('confirm-group')).toBe(
    true,
  )
})

test('57 WA.12 (review D1): Move and Cancel sit in a div.save-actions that is a child of the group', async () => {
  await loaded()
  await askFor('0.0.0.0:23611')
  const actions = cancel().parentElement!
  expect(actions.tagName, 'a div').toBe('DIV')
  expect(actions.classList.contains('save-actions'), 'save-actions').toBe(true)
  expect(actions.parentElement, 'a child of the group').toBe(group())
  expect(confirmMove().parentElement, 'Move in the same row').toBe(actions)
})

test('57 WA.12 (review D2): the moved panel is a section with the class signin-panel', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  const section = byId('moved')
  expect(section.tagName, 'a section').toBe('SECTION')
  expect(section.classList.contains('signin-panel'), 'signin-panel').toBe(true)
})

test('57 WA.12 (review D2): the moved command is a code element with the class mono', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  expect(byId('moved-command').classList.contains('mono'), 'mono').toBe(true)
})

test('57 WA.7 (review): the moved link sits in a paragraph of its own, not inline in the sentence before the way back', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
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
    await movedTo(main, '0.0.0.0:23611')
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

test('57 WA.7 (review S2): with the row effective unknown, the way-back line and its command are not rendered', async () => {
  const { main } = await loaded({
    settings: webRow({ effective: null }),
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  expect(document.getElementById('moved-command'), 'no command').toBeNull()
  expect(
    within(byId('moved')).queryByText(en('settings-web-moved-back')),
    'no way-back line',
  ).toBeNull()
})

// ── 64 LO.7 to LO.9: the dirty note, the command's words, the confirm's command ──

/** The command's words are spans of their own, split by plain spaces, and the
 * text is the one the string gives (64 LO.8). */
function expectCommandWords(command: HTMLElement, address: string) {
  const words = Array.from(command.querySelectorAll('span.command-word'))
  expect(
    words.map((w) => w.textContent),
    'pai, node, set, web-listen',
  ).toEqual(['pai', 'node', 'set', 'web-listen'])
  for (const w of words)
    expect(w.className, 'the one class').toBe('command-word')
  for (const w of words.slice(0, -1))
    expect(w.nextSibling?.textContent, 'a plain space after').toBe(' ')
  expect(command.textContent, 'the text unchanged').toBe(
    en('settings-web-moved-command', address),
  )
  expect(command.textContent?.endsWith(` ${address}`), 'the address last').toBe(
    true,
  )
}

test('64 LO.7: the Web UI note goes while the confirm warns about the typed address, and the confirm shows', async () => {
  const { main } = await loaded({
    settings: webRow({
      value: '127.0.0.1:23601',
      effective: '127.0.0.1:23601',
    }),
  })
  expect(
    within(fieldOf(main)).queryByText(en('instance-address-local')),
    'clean: the note shows',
  ).not.toBeNull()
  await askFor('0.0.0.0:23611')
  expect(notice('network'), 'the network Notice shows').not.toBeNull()
  expect(
    within(fieldOf(main)).queryByText(en('instance-address-local')),
    'dirty: no note',
  ).toBeNull()
})

test('64 LO.9 (amended by 64 LO2b.3): the local Notice starts with its sentence, and the command is in the Notice but outside the sentence', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  const p = notice('local')!
  expect(
    p.textContent?.startsWith(en('settings-web-move-local', '127.0.0.1:23611')),
    'the sentence first',
  ).toBe(true)
  const { command } = localParts(p, '127.0.0.1:23611', '0.0.0.0:23601')
  expect(command?.textContent, 'the command text').toBe(
    en('settings-web-moved-command', '0.0.0.0:23601'),
  )
})

// ── 64 LO2b: the confirm's command on a block line of its own ───────────

/** The confirm's local Notice split as LO2b asks: the element holding the
 * sentence alone, and the element holding the command text. Neither is taken
 * by its class: the structure is what the review asks for. */
function localParts(p: HTMLElement, target: string, address: string) {
  const sentenceText = en('settings-web-move-local', target)
  const commandText = en('settings-web-moved-command', address)
  const all = Array.from(p.querySelectorAll<HTMLElement>('*'))
  // The outermost element whose text is the sentence alone (the sentence's own
  // container, not the Notice, whose text also holds the command).
  const sentence = all.find((el) => el.textContent?.trim() === sentenceText)
  const command = all.find(
    (el) =>
      el.textContent?.trim() === commandText &&
      !(sentence !== undefined && sentence.contains(el)),
  )
  return { sentence: sentence ?? null, command: command ?? null }
}

test('64 LO2b.1: with only the network Notice showing, the confirm has no command block at all', async () => {
  await loaded({
    settings: webRow({ value: null, effective: '127.0.0.1:23601' }),
  })
  await askFor('[fd12:3456:789a:1::abcd]:23611')
  expect(notice('network'), 'the network Notice shows').not.toBeNull()
  expect(notice('local'), 'no local Notice').toBeNull()
  expect(
    group()!.querySelectorAll('span.command-word').length,
    'no command words in the confirm',
  ).toBe(0)
})

test('64 LO2b.2: the sentence holds the sentence alone: no code and no command word inside its element', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  const { sentence } = localParts(
    notice('local')!,
    '127.0.0.1:23611',
    '0.0.0.0:23601',
  )
  expect(sentence, 'the sentence element').not.toBeNull()
  expect(sentence!.textContent?.trim(), 'the sentence text').toBe(
    en('settings-web-move-local', '127.0.0.1:23611'),
  )
  expect(
    sentence!.querySelector('code, .command-word'),
    'no command inside',
  ).toBeNull()
})

test('64 LO2b.3: the command is in the Notice and not inside the sentence element, and the sentence is not inside the command', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  const p = notice('local')!
  const { sentence, command } = localParts(
    p,
    '127.0.0.1:23611',
    '0.0.0.0:23601',
  )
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

test('64 LO2b.4: the confirm command after the split still holds pai, node, set and web-listen in spans of their own', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  const { command } = localParts(
    notice('local')!,
    '127.0.0.1:23611',
    '0.0.0.0:23601',
  )
  expectCommandWords(command!, '0.0.0.0:23601')
})

test('64 LO.8: the moved command holds pai, node, set and web-listen in spans of their own, split by plain spaces, with its text unchanged', async () => {
  const { main } = await loaded({
    settingsPut: () => reply(200, { url: MOVED_URL }),
  })
  await movedTo(main, '[fd12:3456:789a:1::abcd]:23611')
  const command = byId('moved-command')
  expect(command.classList.contains('moved-wrap'), 'moved-wrap stays').toBe(
    true,
  )
  expectCommandWords(command, '0.0.0.0:23601')
})

test('64 LO.8: the confirm command has the same words (its code.mono is rendered as the panel command)', async () => {
  await loaded({ settings: webRow({ effective: '0.0.0.0:23601' }) })
  await askFor('127.0.0.1:23611')
  const code = notice('local')!.querySelector('code.mono') as HTMLElement
  expect(code, 'the code element').not.toBeNull()
  expectCommandWords(code, '0.0.0.0:23601')
})
