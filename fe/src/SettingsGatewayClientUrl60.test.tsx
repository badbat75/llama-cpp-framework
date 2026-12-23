// fe/src/SettingsGatewayClientUrl60.test.tsx
// Brief 60 (fe/briefs/60-gateway-client-url.md), slice CU: the Settings > Gateway
// page shows the client base URL with a Copy button. "60 CU.n" is the brief's
// criterion n. The three new English texts are written here as the brief gives
// them: the harness's EN map does not carry them, and `en()` would throw on them.
// CU.9 (layout) and CU.10 (forced colours) are not turned into tests here: jsdom
// draws no boxes and applies no sheet, so they are the UX check's.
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
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  settingsWith,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const GET = '/api/settings'
const SWITCH = '/api/gateway/enabled'
const URL = 'http://10.1.2.3:23600/v1'
const COPY_NAME = 'Copy client base URL'
const SELECTED = 'Not copied: the URL is selected, copy it from there.'
const COPIED = en('page-copied')

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  Reflect.deleteProperty(document, 'execCommand')
  window.getSelection()?.removeAllRanges()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The page's host as the browser shows it (`location.hostname`). jsdom fixes
 * its own host at `localhost`, so the global is stood in for, as
 * SettingsWebMove57 does. */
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

/** The clipboard of the browser, as a page sees it in a secure context. */
function stubClipboard(writeText: (text: string) => Promise<void>) {
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
}

/** The app signed in, then moved to the Gateway page as a visitor moves. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  return { bff, main: screen.getByRole('main'), unmount: view.unmount }
}

/** The page once its Switch is there (installed). */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await within(r.main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return r
}

/** The page once the read says the gateway is not installed. */
async function loadedNotInstalled(options: BffOptions = {}) {
  const r = await open(options)
  await waitFor(() =>
    expect(
      within(r.main).getByText(en('settings-gateway-not-installed')),
    ).toBeTruthy(),
  )
  return r
}

/** Advances the fake clock by `ms` in 500 ms slices, each one settled. */
async function tickSlices(ms: number) {
  for (let done = 0; done < ms; done += 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(500)
    })
  }
}

const sw = (): HTMLInputElement =>
  screen.getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement

const urlOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('span#settings-gateway-client-url')

const copyOf = (main: HTMLElement): HTMLButtonElement | null =>
  main.querySelector<HTMLButtonElement>(
    'button#settings-gateway-client-url-copy',
  )

const statusEl = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('p#settings-gateway-client-url-status')

const statusOf = (main: HTMLElement): string =>
  statusEl(main)?.textContent?.trim() ?? ''

const copyButton = (main: HTMLElement): HTMLButtonElement =>
  within(main).getByRole('button', { name: COPY_NAME }) as HTMLButtonElement

const selectedText = (): string => window.getSelection()?.toString() ?? ''

/** The settings body with the gateway's listen row replaced. */
const listenAt = (value: string | null, effective: string | null) =>
  settingsWith({
    'gateway.listen': {
      value,
      effective,
      reason:
        effective === null
          ? { key: 'node-listen-invalid', args: [String(value)] }
          : null,
    },
  })

// ── CU.1: the row ───────────────────────────────────────────────────────

test('60 CU.1 (amended by 68 GQ.1): dl.assets holds two dt in order, Source, Client base URL; the second dd holds the field control, then the status line', async () => {
  const { main } = await loaded()
  const dl = main.querySelector('dl.assets')!
  const dts = Array.from(dl.querySelectorAll('dt'))
  expect(dts.map((dt) => dt.textContent?.trim())).toEqual([
    en('settings-source'),
    'Client base URL',
  ])
  expect(dl.querySelectorAll('dd').length, 'source, URL').toBe(2)
  const urlDd = dts[1]!.nextElementSibling as HTMLElement
  expect(urlDd.tagName).toBe('DD')
  expect(
    Array.from(urlDd.children).map((el) => `${el.tagName}#${el.id}`),
    'the field control, then the status line',
  ).toEqual(['DIV#', `P#settings-gateway-client-url-status`])
  const field = urlDd.children[0] as HTMLElement
  expect(field.classList.contains('field-control')).toBe(true)
  expect(
    Array.from(field.children).map((el) => `${el.tagName}#${el.id}`),
    'the URL, then the button',
  ).toEqual([
    'SPAN#settings-gateway-client-url',
    'BUTTON#settings-gateway-client-url-copy',
  ])
  expect(urlDd.nextElementSibling, 'the last dd of the list').toBeNull()
})

test('60 CU.1: the URL is span.mono text, with no link around it', async () => {
  const { main } = await loaded()
  const url = urlOf(main)!
  expect(url.tagName).toBe('SPAN')
  expect(url.classList.contains('mono')).toBe(true)
  expect(url.textContent).toBe(URL)
  expect(url.closest('a'), 'no link').toBeNull()
})

test('60 CU.1: the status line is in the DOM, a role status, and empty until a copy', async () => {
  const { main } = await loaded()
  const status = statusEl(main)!
  expect(status.getAttribute('role')).toBe('status')
  expect(status.textContent?.trim()).toBe('')
})

// ── CU.2: the host ──────────────────────────────────────────────────────

test.each([
  ['10.0.0.9', '127.0.0.1:23600', 'http://127.0.0.1:23600/v1'],
  ['10.0.0.9', '[::1]:23600', 'http://[::1]:23600/v1'],
  ['node.lan', '0.0.0.0:23600', 'http://node.lan:23600/v1'],
  ['node.lan', '[::]:23600', 'http://node.lan:23600/v1'],
  ['[fd00::5]', '0.0.0.0:23600', 'http://[fd00::5]:23600/v1'],
  ['node.lan', '192.168.1.5:23650', 'http://192.168.1.5:23650/v1'],
  ['node.lan', '127.0.0.2:23600', 'http://127.0.0.2:23600/v1'],
])(
  '60 CU.2: page host %s, listen %s: the URL is %s',
  async (host, effective, url) => {
    fromHost(host)
    const { main } = await loaded({ settings: listenAt(effective, effective) })
    expect(urlOf(main)?.textContent).toBe(url)
  },
)

test("60 CU.2: the URL is the arrival read's: a poll that changes the Switch leaves it as it was, and reads no settings (amended by 62 GE.1)", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await loaded({
    gatewayEnabled: () =>
      reply(200, { installed: true, enabled: true, state: 'active' }),
  })
  // 62 GE.1: the session's first gateway read is the nav's (the harness answers
  // it with `navGateway`); this test's poll is the next one.
  expect(
    bff.to('GET', '/api/gateway/enabled'),
    'the nav read of the gateway came first',
  ).toHaveLength(1)
  const reads = bff.to('GET', GET).length
  expect(urlOf(main)?.textContent).toBe(URL)
  await tickSlices(5000)
  expect(sw().checked, 'the poll answered: the Switch is on').toBe(true)
  expect(bff.to('GET', SWITCH).length, 'the poll read').toBeGreaterThanOrEqual(
    1,
  )
  expect(urlOf(main)?.textContent, 'the URL unchanged').toBe(URL)
  expect(bff.to('GET', GET).length, 'no settings read by the poll').toBe(reads)
})

// ── CU.3: when there is no URL ──────────────────────────────────────────

test('60 CU.3: the gateway not installed: no third dt, no URL, no button, no status line', async () => {
  const { main } = await loadedNotInstalled({
    settings: {
      ...SETTINGS,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    },
  })
  expect(urlOf(main)).toBeNull()
  expect(copyOf(main)).toBeNull()
  expect(statusEl(main)).toBeNull()
  expect(main.querySelector('dl')).toBeNull()
})

test('60 CU.3: a poll that reads the gateway not installed takes the URL away (amended by 62 GE.1)', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await loaded({
    gatewayEnabled: () =>
      reply(200, { installed: false, enabled: false, state: 'inactive' }),
  })
  // 62 GE.1: the session's first gateway read is the nav's (the harness answers
  // it with `navGateway`); this test's poll is the next one.
  expect(
    bff.to('GET', '/api/gateway/enabled'),
    'the nav read of the gateway came first',
  ).toHaveLength(1)
  expect(urlOf(main), 'shown before the poll').not.toBeNull()
  await tickSlices(5000)
  expect(urlOf(main)).toBeNull()
  expect(copyOf(main)).toBeNull()
  expect(statusEl(main)).toBeNull()
})

test('60 CU.3: a 422 gateway-not-installed on the Switch renders the page without the URL', async () => {
  const { main } = await loaded({
    gatewayPut: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(
      within(main).getByText(en('settings-gateway-not-installed')),
    ).toBeTruthy(),
  )
  expect(urlOf(main)).toBeNull()
  expect(copyOf(main)).toBeNull()
  expect(statusEl(main)).toBeNull()
})

test('60 CU.3: effective null (a refused value): no third dt, no URL, no button, no status; the Notice still says why', async () => {
  const { main } = await loaded({
    settings: listenAt('bogus', null),
  })
  expect(
    Array.from(main.querySelectorAll('dl.assets dt')).map((dt) =>
      dt.textContent?.trim(),
    ),
  ).toEqual([en('settings-source')])
  expect(urlOf(main)).toBeNull()
  expect(copyOf(main)).toBeNull()
  expect(statusEl(main)).toBeNull()
})

test.each([
  ['a host name, not an address', 'localhost:23600'],
  ['no port', '127.0.0.1'],
  ['a bracketed IPv6 with no port', '[::1]'],
  ['words', 'not-an-address'],
  ['an octet above 255', '256.0.0.1:23600'],
])(
  '60 CU.3: effective is %s (%s): no URL row, button or status',
  async (_what, effective) => {
    const { main } = await loaded({ settings: listenAt(effective, effective) })
    expect(urlOf(main)).toBeNull()
    expect(copyOf(main)).toBeNull()
    expect(statusEl(main)).toBeNull()
  },
)

test('60 CU.3: a zone id gets no row: a browser URL cannot hold it', async () => {
  const { main } = await loaded({
    settings: listenAt('[fe80::1%2]:23600', '[fe80::1%2]:23600'),
  })
  expect(urlOf(main)).toBeNull()
  expect(copyOf(main)).toBeNull()
  expect(statusEl(main)).toBeNull()
})

// ── CU.4: the button ────────────────────────────────────────────────────

test('60 CU.4: the button is type button, class ot-add, with the visually hidden name Copy client base URL', async () => {
  const { main } = await loaded()
  const button = copyButton(main)
  expect(button.id).toBe('settings-gateway-client-url-copy')
  expect(button.getAttribute('type')).toBe('button')
  expect(button.classList.contains('ot-add')).toBe(true)
  expect(button.querySelector('span.visually-hidden')?.textContent).toBe(
    COPY_NAME,
  )
})

test('60 CU.4: the button is named Copy client base URL for the accessible name', async () => {
  const { main } = await loaded()
  expect(within(main).getByRole('button', { name: COPY_NAME })).toBe(
    copyOf(main),
  )
})

test('60 CU.4 (amended by 61 GK.6): in the tab order the Switch comes first, then the Copy button, then the Address and limits section, then the keys opener', async () => {
  const { main } = await loaded({ gatewayKeys: () => reply(200, { keys: [] }) })
  await within(main).findByText(en('gateway-keys-empty'))
  const ids = Array.from(
    main.querySelectorAll('a, button, input, select, textarea, [tabindex]'),
  )
    .filter((el) => el.closest('nav') === null)
    .filter((el) => el.tagName !== 'H1')
    .map((el) => el.id || el.getAttribute('href'))
  expect(ids.slice(0, 4)).toEqual([
    'settings-gateway-switch',
    '#/traffic',
    '#/logs/gateway',
    'settings-gateway-client-url-copy',
  ])
  expect(ids).toContain('gateway-settings-save')
  expect(ids[ids.length - 1]).toBe('gateway-keys-new')
})

test('60 CU.4: the Copy button is never disabled, not even while the Switch writes', async () => {
  let release!: (r: Response) => void
  const put = new Promise<Response>((r) => {
    release = r
  })
  const { main } = await loaded({ gatewayPut: () => put })
  fireEvent.click(sw())
  await waitFor(() => expect(sw().getAttribute('aria-disabled')).toBe('true'))
  const button = copyButton(main)
  expect(button.disabled, 'not disabled').toBe(false)
  expect(button.hasAttribute('aria-disabled'), 'no aria-disabled').toBe(false)
  release(reply(200, { enabled: true, state: 'active' }))
  await waitFor(() =>
    expect(
      main.querySelector('#settings-gateway-status')?.textContent?.trim(),
    ).toBe(en('settings-gateway-turned-on')),
  )
})

// ── CU.5: a copy that lands ─────────────────────────────────────────────

test('60 CU.5: a press calls writeText once with exactly the URL; when it resolves the status reads Copied.', async () => {
  const writeText = vi.fn(() => Promise.resolve())
  stubClipboard(writeText)
  const { main } = await loaded()
  const button = copyButton(main)
  button.focus()
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(COPIED))
  expect(writeText).toHaveBeenCalledTimes(1)
  expect(writeText).toHaveBeenCalledWith(URL)
})

test('60 CU.5: a copy keeps the focus on the button and sends no request (amended by 62 GE.1)', async () => {
  stubClipboard(() => Promise.resolve())
  const { bff, main } = await loaded()
  // 62 GE.1: the nav's read of the gateway may land after the Switch: wait for it.
  await quiet(bff)
  const button = copyButton(main)
  button.focus()
  const before = bff.calls.length
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(COPIED))
  expect(document.activeElement, 'the focus stays on the button').toBe(button)
  expect(bff.calls.length, 'no request sent').toBe(before)
})

// ── CU.6: no clipboard, or a refusal ────────────────────────────────────

test.each([
  [
    'the clipboard is missing',
    () => Reflect.deleteProperty(navigator, 'clipboard'),
  ],
  [
    'writeText rejects',
    () => stubClipboard(() => Promise.reject(new Error('denied'))),
  ],
])(
  '60 CU.6: %s: the URL is selected, the selected status shows, the focus stays on the button',
  async (_why, setup) => {
    setup()
    const { main } = await loaded()
    const button = copyButton(main)
    button.focus()
    fireEvent.click(button)
    await waitFor(() => expect(statusOf(main)).toBe(SELECTED))
    expect(selectedText(), 'the selection is exactly the URL').toBe(URL)
    expect(document.activeElement, 'the focus stays on the button').toBe(button)
  },
)

test('60 CU.6: no execCommand fallback, when the clipboard refuses', async () => {
  const exec = vi.fn(() => false)
  Object.defineProperty(document, 'execCommand', {
    value: exec,
    configurable: true,
  })
  stubClipboard(() => Promise.reject(new Error('denied')))
  const { main } = await loaded()
  const button = copyButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(SELECTED))
  expect(exec, 'document.execCommand is not called').not.toHaveBeenCalled()
})

// ── CU.7: pressed again, and a late answer ──────────────────────────────

test('60 CU.7: each press empties the status first, so a second Copied. is said again', async () => {
  let presses = 0
  let resolveSecond!: () => void
  const second = new Promise<void>((r) => {
    resolveSecond = r
  })
  stubClipboard(() => {
    presses += 1
    return presses === 1 ? Promise.resolve() : second
  })
  const { main } = await loaded()
  const button = copyButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(COPIED))
  fireEvent.click(button)
  expect(statusOf(main), 'emptied at once, before the second answer').toBe('')
  resolveSecond()
  await waitFor(() => expect(statusOf(main)).toBe(COPIED))
})

test('60 CU.7: an answer that arrives after a later press sets nothing', async () => {
  let presses = 0
  let rejectFirst!: (e: Error) => void
  const first = new Promise<void>((_resolve, reject) => {
    rejectFirst = reject
  })
  stubClipboard(() => {
    presses += 1
    return presses === 1 ? first : Promise.resolve()
  })
  const { main } = await loaded()
  const button = copyButton(main)
  fireEvent.click(button)
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(COPIED))
  await act(async () => {
    rejectFirst(new Error('late refusal'))
  })
  await act(async () => {})
  expect(statusOf(main), 'the second press outcome stays').toBe(COPIED)
  expect(selectedText(), 'nothing selected by the late refusal').not.toBe(URL)
})

test('60 CU.7: an answer that arrives after the page left sets nothing', async () => {
  let rejectLate!: (e: Error) => void
  const late = new Promise<void>((_resolve, reject) => {
    rejectLate = reject
  })
  stubClipboard(() => late)
  const { main, unmount } = await loaded()
  fireEvent.click(copyButton(main))
  window.getSelection()?.removeAllRanges()
  await act(async () => {
    unmount()
  })
  await act(async () => {
    rejectLate(new Error('late refusal'))
  })
  await act(async () => {})
  expect(
    selectedText(),
    'the URL is not selected after the page left',
  ).not.toBe(URL)
})

// ── CU.8: the screen reader ─────────────────────────────────────────────

test('60 CU.8: the status speaks, and the URL span is not a live region', async () => {
  const { main } = await loaded()
  expect(statusEl(main)?.getAttribute('role')).toBe('status')
  const url = urlOf(main)!
  expect(url.hasAttribute('aria-live'), 'no aria-live').toBe(false)
  expect(url.hasAttribute('role'), 'no role').toBe(false)
})

// ── CU.7 (review): the no-clipboard second press is said again ──────────

test('60 CU.7: with no clipboard, a second press empties the status before it sets the selected text again, so the DOM changes and it is said again', async () => {
  Reflect.deleteProperty(navigator, 'clipboard')
  const { main } = await loaded()
  const button = copyButton(main)
  fireEvent.click(button)
  await waitFor(() => expect(statusOf(main)).toBe(SELECTED))
  const status = statusEl(main)!
  const observer = new MutationObserver(() => {})
  observer.observe(status, {
    childList: true,
    characterData: true,
    subtree: true,
  })
  fireEvent.click(button)
  expect(
    observer.takeRecords().length,
    'the status is written again: it empties, then reads the same line',
  ).toBeGreaterThan(0)
  observer.disconnect()
  expect(statusOf(main)).toBe(SELECTED)
})

// ── CU.2 / CU.3 (review): effective shapes that are not a socket address ─

test.each([
  ['an empty port', '1.2.3.4:'],
  ['userinfo', 'u:p@1.2.3.4:80'],
  ['a path', '1.2.3.4:80/x'],
  ['a short IPv4 that the URL parser rewrites', '127.1:23600'],
  ['a leading-zero IPv4 that the URL parser rewrites', '010.1.2.3:23600'],
])(
  '60 CU.3: effective with %s (%s): no URL row, button or status',
  async (_what, effective) => {
    const { main } = await loaded({ settings: listenAt(effective, effective) })
    expect(urlOf(main)).toBeNull()
    expect(copyOf(main)).toBeNull()
    expect(statusEl(main)).toBeNull()
  },
)
