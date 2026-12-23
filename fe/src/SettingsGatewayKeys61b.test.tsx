// fe/src/SettingsGatewayKeys61b.test.tsx
// Brief 61 (fe/briefs/61-gateway-keys.md), slice GK2b: the create form in place,
// the plain-HTTP note, the client check and one POST with the trimmed name, the
// answers, the one-time panel, Copy and Done. "61 GK.n" is the brief's criterion
// n. GK2a (the card, the list, the delete) is in SettingsGatewayKeys61a.test.tsx.
// Layout, reflow and the focus ring are the UX check's, not jsdom's.
// Poll tests use the fake clock in exact steps (as SettingsGatewayLive59): no
// waitFor under fake timers, the answers settle on the real queue between steps.
import {
  act,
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
  navigate,
  reply,
  rowName,
  SETTINGS,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const KEYS_PATH = '/api/gateway/keys'
const POLL = '/api/gateway/enabled'

/** The brief's keys (as GK2a's file) and the key made here. */
const LAPTOP = {
  id: '3f2a9c01',
  name: 'laptop',
  created: 1765378800,
  createdBy: 'emiliano',
}
const OPENCODE = {
  id: '0b71de44',
  name: 'opencode',
  created: 1765271520,
  createdBy: 'anna',
}
const TWO = { keys: [LAPTOP, OPENCODE] }
const NEW_ID = '5c0ffee1'
const NEW_NAME = 'tablet'
const NEW_ROW = {
  id: NEW_ID,
  name: NEW_NAME,
  created: 1765378860,
  createdBy: 'emiliano',
}
const THREE = { keys: [LAPTOP, OPENCODE, NEW_ROW] }
/** The key text: `pai_` + 8 + `_` + 64 hex, 77 characters. */
const SECRET = `pai_${NEW_ID}_${'ab'.repeat(32)}`
const CREATED = { id: NEW_ID, key: SECRET }

const SIGN_IN_PAGE = { level: 1, name: en('signin-title') }
const ENDED = (): Promise<Response> =>
  Promise.resolve(reply(401, { key: 'session-required', args: [] }))
const REVOKED = (): Promise<Response> =>
  Promise.resolve(reply(403, { key: 'session-not-administrator', args: [] }))

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  Reflect.deleteProperty(document, 'execCommand')
  window.getSelection()?.removeAllRanges()
  secure(undefined)
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** `window.isSecureContext`; `undefined` removes it, as jsdom has it. */
function secure(value: boolean | undefined) {
  const w = window as unknown as { isSecureContext?: boolean }
  if (value === undefined) delete w.isSecureContext
  else
    Object.defineProperty(window, 'isSecureContext', {
      configurable: true,
      value,
    })
}

/** The browser's clipboard, as a page sees it in a secure context. */
function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
}

/** Fake timers for the page's own timers only; fetch's streams stay real. */
function exactClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

/** Lets the pending answers settle on the real queue, at the current instant. */
async function settle() {
  for (let i = 0; i < 10; i++) {
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
  }
}

/** The app signed in, then the Gateway page with its list read. */
async function listed(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: SETTINGS,
    gatewayKeys: () => reply(200, TWO),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  return { bff, main }
}

/** The app signed in, then the Gateway page with its Switch only (no card needed). */
async function onPage(options: BffOptions = {}) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return { bff, main }
}

/** The same page on the fake clock; the table is read by `settle`. */
async function listedOnFakeClock(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: SETTINGS,
    gatewayKeys: () => reply(200, TWO),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  exactClock()
  navigate(HASH)
  await settle()
  const main = screen.getByRole('main')
  expect(
    main.querySelector('table'),
    'the list is read on the fake clock',
  ).not.toBeNull()
  return { bff, main }
}

const opener = (main: HTMLElement): HTMLButtonElement =>
  within(main).getByRole('button', {
    name: en('gateway-keys-new'),
  }) as HTMLButtonElement

const formOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('form')

/** The form, which must be open: its absence is the red, named. */
const formNow = (main: HTMLElement): HTMLElement => {
  const f = formOf(main)
  expect(f, 'the New API key form is open').not.toBeNull()
  return f!
}

const nameOf = (main: HTMLElement): HTMLInputElement =>
  within(formNow(main)).getByRole('textbox', {
    name: en('gateway-key-name'),
  }) as HTMLInputElement

const createOf = (main: HTMLElement): HTMLButtonElement =>
  within(formNow(main)).getByRole('button', {
    name: en('create-button'),
  }) as HTMLButtonElement

const cancelOf = (main: HTMLElement): HTMLButtonElement =>
  within(formNow(main)).getByRole('button', {
    name: en('create-cancel'),
  }) as HTMLButtonElement

/** The text of the elements `aria-describedby` names, joined. */
const descriptionOf = (el: Element): string =>
  (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')

const formStatusOf = (main: HTMLElement): string =>
  formNow(main).querySelector('[role="status"]')?.textContent?.trim() ?? ''

/** Opens the form, types the name and presses Create; returns the form's Create. */
async function openAndType(main: HTMLElement, name: string) {
  fireEvent.click(opener(main))
  const field = nameOf(main)
  fireEvent.change(field, { target: { value: name } })
  return createOf(main)
}

/** The panel once a create answered 201 with the key. */
async function madeOf(main: HTMLElement, name = NEW_NAME) {
  fireEvent.click(await openAndType(main, name))
  return within(main).findByRole('group', {
    name: en('gateway-key-made-title', name),
  })
}

const copyOf = (main: HTMLElement): HTMLButtonElement =>
  within(main).getByRole('button', {
    name: en('gateway-key-copy'),
  }) as HTMLButtonElement

const doneOf = (main: HTMLElement): HTMLButtonElement =>
  within(main).getByRole('button', {
    name: en('gateway-key-done'),
  }) as HTMLButtonElement

const keyTextOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('span#gateway-key-text')

const statusOfPanel = (main: HTMLElement): string =>
  main.querySelector('p#gateway-key-copy-status')?.textContent?.trim() ?? ''

// 62 GE.1: the session's one read of the gateway is the nav's, sent on
// arrival, so the polls are the reads after it.
const pollsOf = (bff: { to: (m: string, p: string) => unknown[] }) => {
  const reads = bff.to('GET', POLL).length
  expect(
    reads,
    'the nav read of the gateway came first',
  ).toBeGreaterThanOrEqual(1)
  return reads - 1
}

const keyReadsOf = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', KEYS_PATH).length

const createsOf = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('POST', KEYS_PATH) as { body: unknown }[]

const selectedText = (): string => window.getSelection()?.toString() ?? ''

// ── GK.7: the form ──────────────────────────────────────────────────────

test('61 GK.7: the + opens a form right after it, named by its heading, with the focus on Name, the hint on Name, Create and Cancel', async () => {
  const { main } = await listed()
  fireEvent.click(opener(main))
  expect(opener(main).getAttribute('aria-expanded')).toBe('true')
  const form = formNow(main)
  expect(opener(main).nextElementSibling).toBe(form)
  expect(within(main).getByRole('form', { name: en('gateway-keys-new') })).toBe(
    form,
  )
  expect(
    within(form).getByRole('heading', {
      level: 3,
      name: en('gateway-keys-new'),
    }),
  ).toBeTruthy()
  const name = nameOf(main)
  expect(name.getAttribute('autocomplete')).toBe('off')
  expect(descriptionOf(name)).toContain(en('gateway-key-name-hint'))
  expect(document.activeElement).toBe(name)
  const create = createOf(main)
  expect(create.getAttribute('type')).toBe('submit')
  expect(create.classList.contains('primary')).toBe(true)
  expect(cancelOf(main).classList.contains('secondary')).toBe(true)
})

test.each([
  ['the + pressed again', (main: HTMLElement) => fireEvent.click(opener(main))],
  ['Cancel', (main: HTMLElement) => fireEvent.click(cancelOf(main))],
  [
    'Escape',
    (main: HTMLElement) => fireEvent.keyDown(nameOf(main), { key: 'Escape' }),
  ],
])(
  '61 GK.7: %s closes the form, empties it, and puts the focus on the +',
  async (_how, close) => {
    const { main } = await listed()
    fireEvent.click(opener(main))
    fireEvent.change(nameOf(main), { target: { value: 'half typed' } })
    close(main)
    await waitFor(() => expect(formOf(main)).toBeNull())
    expect(opener(main).getAttribute('aria-expanded')).toBe('false')
    expect(document.activeElement).toBe(opener(main))
    fireEvent.click(opener(main))
    expect(nameOf(main).value, 'reopened empty').toBe('')
  },
)

// ── GK.8: the plain-HTTP note ───────────────────────────────────────────

test('61 GK.8: off a secure context the form shows the plain-HTTP note between Name and the buttons, and Create describes itself by it', async () => {
  secure(false)
  const { main } = await listed()
  fireEvent.click(opener(main))
  const create = createOf(main)
  const noteId = (create.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .find((id) =>
      document
        .getElementById(id)
        ?.textContent?.includes(en('gateway-key-plain-http')),
    )
  expect(noteId, 'Create is described by the note').toBeTruthy()
  const noteBox = document.getElementById(noteId!)!
  const name = nameOf(main)
  expect(
    name.compareDocumentPosition(noteBox) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(
    noteBox.compareDocumentPosition(create) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test.each<[string, boolean | undefined]>([
  ['a secure context (localhost, 127.0.0.1, HTTPS)', true],
  ['a browser that does not define it (jsdom)', undefined],
])(
  '61 GK.8: with %s the form shows no plain-HTTP note',
  async (_what, value) => {
    secure(value)
    const { main } = await listed()
    fireEvent.click(opener(main))
    expect(formNow(main)).toBeTruthy()
    expect(
      within(formNow(main)).queryByText(en('gateway-key-plain-http')),
    ).toBeNull()
    expect(descriptionOf(createOf(main))).not.toContain(
      en('gateway-key-plain-http'),
    )
  },
)

// ── GK.9: the client check and the one POST ─────────────────────────────

test('61 GK.9 (guard, green today): arriving on the page sends no create', async () => {
  const { bff } = await onPage()
  expect(createsOf(bff)).toHaveLength(0)
})

test.each([
  ['Enter in Name', (main: HTMLElement) => fireEvent.submit(formNow(main))],
  ['Create', (main: HTMLElement) => fireEvent.click(createOf(main))],
])(
  '61 GK.9: a blank name, pressed by %s, shows the required words under Name, marks it, focuses it, and sends nothing',
  async (_how, press) => {
    const { bff, main } = await listed()
    fireEvent.click(opener(main))
    fireEvent.change(nameOf(main), { target: { value: '   ' } })
    press(main)
    const name = nameOf(main)
    await waitFor(() =>
      expect(descriptionOf(name)).toContain(en('field-error-required')),
    )
    expect(name.getAttribute('aria-invalid')).toBe('true')
    expect(document.activeElement).toBe(name)
    expect(createsOf(bff)).toHaveLength(0)
  },
)

test('61 GK.9: an edit of Name clears its error', async () => {
  const { main } = await listed()
  fireEvent.click(opener(main))
  fireEvent.click(createOf(main))
  await waitFor(() =>
    expect(descriptionOf(nameOf(main))).toContain(en('field-error-required')),
  )
  fireEvent.change(nameOf(main), { target: { value: 'l' } })
  expect(nameOf(main).getAttribute('aria-invalid')).not.toBe('true')
  expect(descriptionOf(nameOf(main))).not.toContain(en('field-error-required'))
})

test('61 GK.9: one POST carries the trimmed name; while it runs the status reads Creating and Create and Cancel are aria-disabled; a second press sends nothing', async () => {
  let release: (r: Response) => void = () => {}
  const pending = new Promise<Response>((r) => {
    release = r
  })
  const { bff, main } = await listed({
    gatewayKeyCreate: () => pending,
  })
  fireEvent.click(await openAndType(main, '  tablet  '))
  await waitFor(() => expect(createsOf(bff)).toHaveLength(1))
  expect(createsOf(bff)[0]!.body).toEqual({ name: NEW_NAME })
  expect(formStatusOf(main)).toBe(en('create-creating'))
  expect(createOf(main).getAttribute('aria-disabled')).toBe('true')
  expect(cancelOf(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(createOf(main))
  fireEvent.submit(formNow(main))
  expect(createsOf(bff)).toHaveLength(1)
  release(reply(201, CREATED))
  await within(main).findByRole('group', {
    name: en('gateway-key-made-title', NEW_NAME),
  })
})

test('61 GK.7: Escape does not close the form while a create runs', async () => {
  const pending = new Promise<Response>(() => {})
  const { main } = await listed({ gatewayKeyCreate: () => pending })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await waitFor(() => expect(formStatusOf(main)).toBe(en('create-creating')))
  fireEvent.keyDown(nameOf(main), { key: 'Escape' })
  expect(formOf(main), 'the form stays open').not.toBeNull()
  expect(nameOf(main).value).toBe(NEW_NAME)
})

// ── GK.10: Create's answers other than a key ────────────────────────────

test('61 GK.10: a 422 api-key-name-invalid on name marks Name with its words, focuses it, keeps the typed name, and reads the list again at once', async () => {
  const { bff, main } = await listed({
    gatewayKeyCreate: () =>
      reply(422, { key: 'api-key-name-invalid', args: [], field: 'name' }),
  })
  fireEvent.click(await openAndType(main, 'bad;name'))
  const name = nameOf(main)
  await waitFor(() =>
    expect(descriptionOf(name)).toContain(en('api-api-key-name-invalid')),
  )
  expect(name.getAttribute('aria-invalid')).toBe('true')
  expect(document.activeElement).toBe(name)
  expect(name.value).toBe('bad;name')
  expect(keyReadsOf(bff), 'read again at once').toBe(2)
})

test.each<[string, () => Promise<Response>, string, string | null]>([
  [
    '409 api-keys-full',
    () => Promise.resolve(reply(409, { key: 'api-keys-full', args: ['64'] })),
    en('api-api-keys-full', '64'),
    null,
  ],
  [
    '503 api-key-no-random',
    () => Promise.resolve(reply(503, { key: 'api-key-no-random', args: [] })),
    en('api-api-key-no-random'),
    null,
  ],
  [
    '502 api-key-record-invalid',
    () =>
      Promise.resolve(
        reply(502, { key: 'api-key-record-invalid', args: ['Sha256'] }),
      ),
    en('api-api-key-record-invalid', 'Sha256'),
    null,
  ],
  [
    'another 422 key',
    () => Promise.resolve(reply(422, { key: 'some-new-key', args: [] })),
    en('api-other', 'some-new-key'),
    null,
  ],
  [
    '400 client-bad-request',
    () => Promise.resolve(reply(400, { key: 'client-bad-request', args: [] })),
    en('request-failed'),
    null,
  ],
])(
  '61 GK.10: %s shows its words in the form alert, keeps the form as typed, puts the focus on Create, and reads the list again at once',
  async (_what, answer, words) => {
    const { bff, main } = await listed({ gatewayKeyCreate: answer })
    fireEvent.click(await openAndType(main, 'laptop two'))
    await within(formNow(main)).findByText(words)
    expect(nameOf(main).value).toBe('laptop two')
    await waitFor(() => expect(document.activeElement).toBe(createOf(main)))
    expect(keyReadsOf(bff), 'read again at once').toBe(2)
    expect(formNow(main).querySelector('[role="status"]')?.textContent).toBe('')
  },
)

test.each<[string, () => Promise<Response>]>([
  [
    '504 client-timeout',
    () => Promise.resolve(reply(504, { key: 'client-timeout', args: [] })),
  ],
  [
    '503 client-unavailable',
    () => Promise.resolve(reply(503, { key: 'client-unavailable', args: [] })),
  ],
  ['a network failure', () => Promise.reject(new TypeError('Failed to fetch'))],
  ['a 201 with no key', () => Promise.resolve(reply(201, { id: NEW_ID }))],
])(
  '61 GK.10: %s says the key may exist without its text, keeps the form, focuses Create, and reads the list again at once',
  async (_what, answer) => {
    const { bff, main } = await listed({ gatewayKeyCreate: answer })
    fireEvent.click(await openAndType(main, NEW_NAME))
    await within(formNow(main)).findByText(en('gateway-key-create-unknown'))
    expect(nameOf(main).value).toBe(NEW_NAME)
    await waitFor(() => expect(document.activeElement).toBe(createOf(main)))
    expect(keyReadsOf(bff), 'read again at once').toBe(2)
    expect(keyTextOf(main), 'no panel').toBeNull()
  },
)

test.each<[string, () => Promise<Response>]>([
  ['401 session-required', ENDED],
  ['403 session-not-administrator', REVOKED],
])(
  '61 GK.10: a %s on the create ends the session: the sign-in page',
  async (_what, answer) => {
    const { main } = await listed({ gatewayKeyCreate: answer })
    fireEvent.click(await openAndType(main, NEW_NAME))
    expect(await screen.findByRole('heading', SIGN_IN_PAGE)).toBeTruthy()
    expect(main.isConnected, 'the page was replaced').toBe(true)
  },
)

// ── GK.11: the panel ────────────────────────────────────────────────────

test('61 GK.11: a 201 replaces the form with the one-time panel: its heading, the shown-once notice, the key in mono, Copy described by the notice, an empty copy status, and Done (amended by 61 GK.16)', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  const panel = await madeOf(main)
  expect(panel.tagName).toBe('DIV')
  expect(panel.id).toBe('gateway-key-made')
  expect(panel.getAttribute('role')).toBe('group')
  expect(formOf(main), 'the form is gone').toBeNull()
  expect(main.querySelector('#gateway-key-name')).toBeNull()
  expect(panel.querySelector('h3')?.textContent).toBe(
    en('gateway-key-made-title', NEW_NAME),
  )
  within(panel).getByText(en('gateway-key-made-once'))
  const text = keyTextOf(main)!
  expect(text.tagName).toBe('SPAN')
  expect(text.classList.contains('mono')).toBe(true)
  expect(text.textContent).toBe(SECRET)
  const copy = copyOf(main)
  expect(
    copy.classList.contains('primary'),
    'GK.16: Copy is the main step',
  ).toBe(true)
  expect(copy.classList.contains('ot-add'), 'GK.16: no ot-add').toBe(false)
  expect(descriptionOf(copy), 'Copy is described by the notice').toContain(
    en('gateway-key-made-once'),
  )
  expect(
    main.querySelector('p#gateway-key-copy-status')?.getAttribute('role'),
  ).toBe('status')
  expect(statusOfPanel(main)).toBe('')
  expect(
    doneOf(main).classList.contains('secondary'),
    'GK.16: Done is secondary',
  ).toBe(true)
  expect(
    doneOf(main).classList.contains('primary'),
    'GK.16: Done is not primary',
  ).toBe(false)
})

test('61 GK.14: the key span carries the class gateway-key-text, for its min-width and wrap rules', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  expect(keyTextOf(main)?.classList.contains('gateway-key-text')).toBe(true)
})

test('61 GK.11: the focus moves to Copy when the panel shows', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  await waitFor(() => expect(document.activeElement).toBe(copyOf(main)))
})

test('61 GK.11: Escape does nothing in the panel: the panel and the key stay', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  fireEvent.keyDown(copyOf(main), { key: 'Escape' })
  fireEvent.keyDown(document.body, { key: 'Escape' })
  expect(keyTextOf(main)?.textContent).toBe(SECRET)
  expect(main.querySelector('#gateway-key-made')).not.toBeNull()
})

test('61 GK.11: while the panel shows the + carries the class inactive beside ot-add, and after Done it does not', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  expect(opener(main).classList.contains('ot-add')).toBe(true)
  expect(opener(main).classList.contains('inactive')).toBe(true)
  fireEvent.click(doneOf(main))
  await waitFor(() => expect(keyTextOf(main)).toBeNull())
  expect(opener(main).classList.contains('inactive')).toBe(false)
})

test('61 GK.11: the panel element carries the class gateway-key-made, for its h3 spacing rule', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  const panel = await madeOf(main)
  expect(panel.classList.contains('gateway-key-made')).toBe(true)
})

test('61 GK.11: the sheet holds .gateway-key-made > h3:first-child with margin-top var(--space-4), so the h3 clears the + (amended by 61 GK.14)', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  expect(css).toMatch(
    /\.gateway-key-made\s*>\s*h3:first-child\s*\{[^}]*margin-top:\s*var\(--space-4\)/,
  )
})

test('61 GK.11: while the panel shows the + is aria-disabled and pressing it opens nothing', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  expect(opener(main).getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(opener(main))
  expect(formOf(main), 'no form over the panel').toBeNull()
  expect(keyTextOf(main)?.textContent).toBe(SECRET)
})

test('61 GK.11: while the panel shows the 5 s poll sends no read, however long it shows (amended by 62 GE.1)', async () => {
  const { bff, main } = await listedOnFakeClock({
    gatewayKeyCreate: () => reply(201, CREATED),
  })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await settle()
  expect(keyTextOf(main)?.textContent).toBe(SECRET)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15000)
  })
  await settle()
  expect(pollsOf(bff), 'no poll read at 15 s with the key on screen').toBe(0)
})

test('61 GK.11: while the panel shows a beforeunload asks before the tab closes or reloads', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  const leave = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(leave)
  expect(leave.defaultPrevented, 'the browser asks').toBe(true)
  expect(main.querySelector('#gateway-key-made')).not.toBeNull()
})

test('61 GK.11 (guard, green today): with no panel a beforeunload asks nothing', async () => {
  await onPage()
  const leave = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(leave)
  expect(leave.defaultPrevented).toBe(false)
})

// ── GK.12: Copy ─────────────────────────────────────────────────────────

test('61 GK.12: a Copy that lands writes exactly the key once, reads Copied, keeps the focus on Copy, sends no request and no execCommand', async () => {
  const writeText = vi.fn<(text: string) => Promise<void>>(() =>
    Promise.resolve(),
  )
  const exec = vi.fn(() => true)
  stubClipboard(writeText)
  Object.defineProperty(document, 'execCommand', {
    value: exec,
    configurable: true,
  })
  const { bff, main } = await listed({
    gatewayKeyCreate: () => reply(201, CREATED),
  })
  await madeOf(main)
  const before = bff.calls.length
  fireEvent.click(copyOf(main))
  await waitFor(() => expect(statusOfPanel(main)).toBe(en('page-copied')))
  expect(writeText).toHaveBeenCalledTimes(1)
  expect(writeText).toHaveBeenCalledWith(SECRET)
  expect(document.activeElement).toBe(copyOf(main))
  expect(bff.calls.length, 'no request sent by Copy').toBe(before)
  expect(exec, 'no execCommand').not.toHaveBeenCalled()
})

test.each<[string, () => void]>([
  ['no clipboard', () => Reflect.deleteProperty(navigator, 'clipboard')],
  [
    'a refused write',
    () => stubClipboard(() => Promise.reject(new Error('denied'))),
  ],
])(
  '61 GK.12: with %s the key span is selected, the status says so, and the focus stays on Copy',
  async (_what, arrange) => {
    arrange()
    const exec = vi.fn(() => true)
    Object.defineProperty(document, 'execCommand', {
      value: exec,
      configurable: true,
    })
    const { main } = await listed({
      gatewayKeyCreate: () => reply(201, CREATED),
    })
    await madeOf(main)
    fireEvent.click(copyOf(main))
    await waitFor(() =>
      expect(statusOfPanel(main)).toBe(en('gateway-key-copy-selected')),
    )
    expect(selectedText()).toBe(SECRET)
    expect(document.activeElement).toBe(copyOf(main))
    expect(exec, 'no execCommand').not.toHaveBeenCalled()
  },
)

test.each<[string, () => void]>([
  ['with the clipboard', () => stubClipboard(() => Promise.resolve())],
  [
    'without the clipboard',
    () => Reflect.deleteProperty(navigator, 'clipboard'),
  ],
])(
  '61 GK.12: a second press %s empties the status first, so the same outcome is said again',
  async (_what, arrange) => {
    arrange()
    const { main } = await listed({
      gatewayKeyCreate: () => reply(201, CREATED),
    })
    await madeOf(main)
    fireEvent.click(copyOf(main))
    await waitFor(() => expect(statusOfPanel(main)).not.toBe(''))
    const status = main.querySelector('p#gateway-key-copy-status')!
    const seen = new MutationObserver(() => {})
    seen.observe(status, {
      childList: true,
      characterData: true,
      subtree: true,
    })
    fireEvent.click(copyOf(main))
    expect(
      seen.takeRecords().length,
      'the status is written again',
    ).toBeGreaterThan(0)
    seen.disconnect()
    await waitFor(() => expect(statusOfPanel(main)).not.toBe(''))
  },
)

// ── GK.13: Done ─────────────────────────────────────────────────────────

test('61 GK.13: Done drops the key from the document and the selection, after a copy that fell back to the selection', async () => {
  Reflect.deleteProperty(navigator, 'clipboard')
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  fireEvent.click(copyOf(main))
  await waitFor(() => expect(selectedText()).toBe(SECRET))
  fireEvent.click(doneOf(main))
  await waitFor(() => expect(keyTextOf(main)).toBeNull())
  expect(document.body.innerHTML).not.toContain(SECRET)
  expect(selectedText()).not.toContain(SECRET)
})

test('61 GK.13: Done takes the beforeunload listener away: leaving asks nothing again', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  fireEvent.click(doneOf(main))
  await waitFor(() => expect(keyTextOf(main)).toBeNull())
  const leave = new Event('beforeunload', { cancelable: true })
  window.dispatchEvent(leave)
  expect(leave.defaultPrevented).toBe(false)
})

test('61 GK.13: Done makes the + active, collapsed, with the focus on it, and reads the list once: the new row appears', async () => {
  let reads = 0
  const { bff, main } = await listed({
    gatewayKeyCreate: () => reply(201, CREATED),
    gatewayKeys: () => {
      reads += 1
      return reply(200, reads > 1 ? THREE : TWO)
    },
  })
  await madeOf(main)
  fireEvent.click(doneOf(main))
  await waitFor(() => expect(keyTextOf(main)).toBeNull())
  expect(opener(main).getAttribute('aria-disabled')).toBeNull()
  expect(opener(main).getAttribute('aria-expanded')).toBe('false')
  await waitFor(() => expect(document.activeElement).toBe(opener(main)))
  await waitFor(() =>
    expect(
      within(main)
        .getByRole('table', { name: en('gateway-keys-title') })
        .querySelectorAll('tbody > tr'),
    ).toHaveLength(3),
  )
  const rows = within(main)
    .getByRole('table', { name: en('gateway-keys-title') })
    .querySelectorAll('tbody > tr')
  expect(rowName(rows[2]!.querySelector('td')!)).toBe(NEW_NAME)
  expect(keyReadsOf(bff), 'one read at arrival and one after Done').toBe(2)
})

test('61 GK.13: one read at once at Done, then the poll resumes 5 s after: none more at 4 999 ms, one at 5 000 ms (amended by 62 GE.1, 68 NK.4)', async () => {
  const { bff, main } = await listedOnFakeClock({
    gatewayKeyCreate: () => reply(201, CREATED),
  })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await settle()
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15000)
  })
  await settle()
  expect(pollsOf(bff), 'held while the panel shows').toBe(0)
  fireEvent.click(doneOf(main))
  await settle()
  expect(pollsOf(bff), 'one read at once at Done (68 NK.4)').toBe(1)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(4999)
  })
  await settle()
  expect(pollsOf(bff), 'not yet at 4 999 ms after Done').toBe(1)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1)
  })
  await settle()
  expect(pollsOf(bff), 'at 5 000 ms after Done').toBe(2)
})

test('61 GK.11: a Switch write while the panel shows does not resume the poll: no read at 15 s with the key on screen (amended by 62 GE.1)', async () => {
  const { bff, main } = await listedOnFakeClock({
    gatewayKeyCreate: () => reply(201, CREATED),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'active' }),
  })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await settle()
  expect(keyTextOf(main)?.textContent).toBe(SECRET)
  fireEvent.click(
    within(main).getByRole('switch', { name: en('settings-gateway-title') }),
  )
  await settle()
  expect(bff.to('PUT', POLL), 'the Switch write was sent').toHaveLength(1)
  expect(keyTextOf(main)?.textContent, 'the key still shows').toBe(SECRET)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15000)
  })
  await settle()
  expect(pollsOf(bff), 'no poll read at 15 s with the key on screen').toBe(0)
})

test('61 GK.11 (guard, green today): while a create is in flight the poll sends no read at 15 s (amended by 62 GE.1)', async () => {
  const { bff, main } = await listedOnFakeClock({
    gatewayKeyCreate: () => new Promise<Response>(() => {}),
  })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await settle()
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15000)
  })
  await settle()
  expect(pollsOf(bff)).toBe(0)
})

test('61 GK.11 (guard, green today): after a failed create the poll resumes 5 s later: none at 4 999 ms, one at 5 000 ms (amended by 62 GE.1)', async () => {
  const { bff, main } = await listedOnFakeClock({
    gatewayKeyCreate: () => reply(409, { key: 'api-keys-full', args: ['64'] }),
  })
  fireEvent.click(await openAndType(main, NEW_NAME))
  await settle()
  expect(formNow(main).textContent).toContain(en('api-api-keys-full', '64'))
  await act(async () => {
    await vi.advanceTimersByTimeAsync(4999)
  })
  await settle()
  expect(pollsOf(bff), 'not yet at 4 999 ms').toBe(0)
  await act(async () => {
    await vi.advanceTimersByTimeAsync(1)
  })
  await settle()
  expect(pollsOf(bff), 'at 5 000 ms').toBe(1)
})

test('61 GK.13: leaving the page with the panel open drops the key text with the page', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  navigate('#/')
  await waitFor(() =>
    expect(document.querySelector('#gateway-keys')).toBeNull(),
  )
  expect(document.body.innerHTML).not.toContain(SECRET)
})
