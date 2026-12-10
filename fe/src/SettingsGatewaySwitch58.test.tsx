// fe/src/SettingsGatewaySwitch58.test.tsx
// Brief 58 (fe/briefs/58-gateway-switch.md), slice NS7c: the Settings > Gateway
// page's on/off Switch, its state beside it, the outcome said in place, the
// exposure lines before the click, and the read back after it. "58 GS.n" is the
// brief's criterion n. The brief's route is `PUT /api/gateway/enabled` with
// `{"enabled": bool}` (the coordinator's decision, brief section 4). Criteria
// jsdom cannot draw (the focus ring, the 44 px track, the 1 px alignment, 320 px
// without sideways scroll, the screen reader's speech) are the UX check's.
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
  type SettingsBody,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const GET = '/api/settings'
const PUT = '/api/gateway/enabled'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The settings body with the gateway's unit at `enabled` and `state`. */
const body = (
  enabled: boolean,
  state: string,
  over: Partial<SettingsBody> = {},
): SettingsBody => ({
  ...SETTINGS,
  ...over,
  gateway: { installed: true, enabled, state },
})

const OFF = body(false, 'inactive')
const ON = body(true, 'active')

/** One GET /api/settings answer: a body, or a failure of one kind. */
type Read = SettingsBody | 'reject' | 'error' | 'malformed'

/** GET /api/settings answers `reads` in turn; the last one again after them. */
function settingsSeq(...reads: Read[]) {
  let i = 0
  return () => {
    const r = reads[Math.min(i, reads.length - 1)]!
    i += 1
    if (r === 'reject') return Promise.reject(new TypeError('Failed to fetch'))
    if (r === 'error')
      return Promise.resolve(reply(500, { key: 'client-failed', args: [] }))
    if (r === 'malformed') return Promise.resolve(reply(200, {}))
    return Promise.resolve(reply(200, r))
  }
}

/** The app signed in, then moved to `hash` as a visitor moves. */
async function open(options: BffOptions = {}, hash = HASH) {
  const bff = fakeBff({ settings: OFF, ...options })
  const view = render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(hash)
  const rerender = () => view.rerender(<App />)
  return { bff, main: screen.getByRole('main'), rerender }
}

/** The page once its Switch is there (installed). */
async function loaded(options: BffOptions = {}, hash = HASH) {
  const r = await open(options, hash)
  await within(r.main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return r
}

/** The page once its read landed, when the gateway is not installed. */
async function loadedNotInstalled(options: BffOptions = {}) {
  const r = await open(options)
  await waitFor(() =>
    expect(
      within(r.main).getByText(en('settings-gateway-not-installed')),
    ).toBeTruthy(),
  )
  return r
}

const sw = (): HTMLInputElement =>
  screen.getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement

const statusOf = (main: HTMLElement): string =>
  main.querySelector('#settings-gateway-status')?.textContent?.trim() ?? ''

const alertOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('#settings-gateway-alert')

const noteOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('#settings-gateway-note')

const readsOf = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', GET).length

/** Advances the fake clock by `ms`, flushing the page's effects. */
const tick = (ms: number) =>
  act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })

// ── GS.1: the page as loaded ────────────────────────────────────────────

test('58 GS.1 (amended by 61 GK.1, 63 SL.1): under the h1: the intro, the Switch, the stale-state region, the hint, an empty status line, then the dl with Source and Address; the only h2 is the keys card', async () => {
  const { main } = await loaded()
  const h1 = within(main).getByRole('heading', { level: 1 })
  const rest: Element[] = []
  for (let e = h1.nextElementSibling; e; e = e.nextElementSibling) rest.push(e)
  // The page up to and including the dl: the exposure notes and the keys line
  // come after it (GS.9), so nothing is pinned about what follows the dl.
  const upToList = rest.slice(0, rest.findIndex((e) => e.tagName === 'DL') + 1)
  expect(
    upToList.map((e) => `${e.tagName}${e.id ? `#${e.id}` : ''}`),
    'the order of the page up to the dl',
  ).toEqual([
    'P',
    'DIV',
    'DIV',
    'P#settings-gateway-hint',
    'P#settings-gateway-status',
    'DL',
  ])
  expect(rest[0]!.classList.contains('intro'), 'a p.intro').toBe(true)
  expect(rest[1]!.classList.contains('gateway-switch')).toBe(true)
  expect(
    rest[2]!.classList.contains('stale-state'),
    'div.stale-state (63 SL.1)',
  ).toBe(true)
  expect(rest[5]!.classList.contains('assets'), 'dl.assets').toBe(true)
  expect(rest[0]!.textContent?.trim()).toBe(en('settings-gateway-page-intro'))
  expect(rest[3]!.textContent?.trim()).toBe(en('settings-gateway-hint'))
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.id),
    'the only h2 is the keys card title (61 GK.1)',
  ).toEqual(['gateway-keys-title'])
})

test('58 GS.1: the status line is in the DOM, a role status, and empty while nothing changes', async () => {
  const { main } = await loaded()
  const status = main.querySelector('#settings-gateway-status')!
  expect(status.getAttribute('role')).toBe('status')
  expect(status.textContent?.trim()).toBe('')
})

test('58 GS.1: nothing moves the focus to the Switch or the link on load: the focus is on the h1', async () => {
  const { main } = await loaded()
  const h1 = within(main).getByRole('heading', { level: 1 })
  expect(document.activeElement).toBe(h1)
  expect(document.activeElement).not.toBe(sw())
})

test('58 GS.1: the hint reads the brief text beside the Switch, in its own p with the id settings-gateway-hint', async () => {
  const { main } = await loaded()
  const hint = main.querySelector('p#settings-gateway-hint')
  expect(hint, 'the hint paragraph').not.toBeNull()
  expect(hint!.textContent?.trim()).toBe(
    'On starts the gateway now and at every boot; Off stops it and keeps it stopped.',
  )
})

// ── GS.2: the Switch ────────────────────────────────────────────────────

test('58 GS.2: the Switch is a checkbox with role switch, named by the page heading, and carries no aria-checked', async () => {
  const { main } = await loaded()
  const input = main.querySelector('input#settings-gateway-switch')
  expect(input, 'the input').not.toBeNull()
  expect(input!.getAttribute('type')).toBe('checkbox')
  expect(input!.getAttribute('role')).toBe('switch')
  expect(input!.getAttribute('aria-labelledby')).toBe('page-heading')
  expect(input!.hasAttribute('aria-checked'), 'no aria-checked').toBe(false)
  expect(screen.getByRole('switch', { name: 'Gateway' })).toBe(input)
})

test('58 GS.2: the Switch is described by the state beside it and the hint, in that order', async () => {
  const { main } = await loaded()
  const input = main.querySelector('input#settings-gateway-switch')!
  expect(input.getAttribute('aria-describedby')!.split(' ')).toEqual([
    'settings-gateway-state',
    'settings-gateway-hint',
  ])
})

test.each([
  [false, 'inactive', false, 'Off', 'Stopped'],
  [true, 'active', true, 'On', 'Running'],
  [true, 'activating', true, 'On', 'Starting'],
  [false, 'deactivating', false, 'Off', 'Stopping'],
  [true, 'failed', true, 'On', 'Failed'],
])(
  '58 GS.2: enabled %s with state %s: the Switch is checked %s, its word reads %s, the state reads %s, both aria-hidden',
  async (enabled, state, checked, word, label) => {
    const { main } = await loaded({ settings: body(enabled, state) })
    expect(sw().checked).toBe(checked)
    const wordEl = main.querySelector<HTMLElement>('#settings-gateway-word')!
    const stateEl = main.querySelector<HTMLElement>('#settings-gateway-state')!
    expect(wordEl.textContent?.trim()).toBe(word)
    expect(wordEl.getAttribute('aria-hidden')).toBe('true')
    expect(stateEl.textContent?.trim()).toBe(label)
    // The state's text reads in line order; only the shape inside it is hidden
    // (designer review of NS7c, GS.2).
    expect(stateEl.hasAttribute('aria-hidden'), 'the state span is read').toBe(
      false,
    )
    expect(stateEl.querySelector('.shape')?.getAttribute('aria-hidden')).toBe(
      'true',
    )
  },
)

test('58 GS.2: div.gateway-switch holds two items: the Switch with its word, then the state', async () => {
  const { main } = await loaded()
  const row = main.querySelector('div.gateway-switch')!
  const items = Array.from(row.children)
  expect(
    items.map((e) => e.tagName),
    'two spans',
  ).toEqual(['SPAN', 'SPAN'])
  expect(items[0]!.contains(sw()), 'the Switch in the first').toBe(true)
  expect(items[0]!.contains(main.querySelector('#settings-gateway-word'))).toBe(
    true,
  )
  expect(items[1]!.id).toBe('settings-gateway-state')
})

// ── GS.3: turning on and off ────────────────────────────────────────────

test('58 GS.3: a click on the unchecked Switch sends one PUT /api/gateway/enabled with {"enabled": true}', async () => {
  const h = held()
  const { bff } = await loaded({ settings: OFF, gatewayPut: h.answer })
  fireEvent.click(sw())
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({ enabled: true })
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.3: at once the Switch is checked and On, aria-disabled and not disabled, and the status reads turning-on', async () => {
  const h = held()
  const { main } = await loaded({ settings: OFF, gatewayPut: h.answer })
  fireEvent.click(sw())
  expect(sw().checked).toBe(true)
  expect(main.querySelector('#settings-gateway-word')!.textContent).toBe('On')
  expect(sw().getAttribute('aria-disabled')).toBe('true')
  expect(sw().disabled, 'never disabled').toBe(false)
  expect(statusOf(main)).toBe(en('settings-gateway-turning-on'))
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.3: changing the Switch keeps the focus on it and moves no navigation', async () => {
  const h = held()
  const { main } = await loaded({ settings: OFF, gatewayPut: h.answer })
  sw().focus()
  fireEvent.click(sw())
  expect(document.activeElement).toBe(sw())
  expect(window.location.hash).toBe(HASH)
  expect(main.querySelector('h1')).not.toBeNull()
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.3: while aria-disabled a further click sends nothing and leaves the Switch as it is', async () => {
  const h = held()
  const { bff } = await loaded({ settings: OFF, gatewayPut: h.answer })
  fireEvent.click(sw())
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
  fireEvent.click(sw())
  await quiet(bff)
  expect(bff.to('PUT', PUT), 'still one write').toHaveLength(1)
  expect(sw().checked, 'still on').toBe(true)
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.3: an earlier alert is cleared by the next click, which then shows the turning-on status', async () => {
  const h = held()
  let n = 0
  const { main } = await loaded({
    settings: OFF,
    gatewayPut: () => {
      n += 1
      return n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : h.answer()
    },
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(alertOf(main)?.textContent?.trim()).toBe(
      en('api-client-unavailable'),
    ),
  )
  fireEvent.click(sw())
  await waitFor(() => expect(alertOf(main)).toBeNull())
  expect(statusOf(main)).toBe(en('settings-gateway-turning-on'))
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.3: an earlier note is cleared by the click', async () => {
  const h = held()
  const { main } = await loaded({
    settings: body(false, 'active'),
    gatewayPut: h.answer,
  })
  expect(noteOf(main)?.textContent?.trim()).toBe(
    en('settings-gateway-started-by-hand'),
  )
  fireEvent.click(sw())
  await waitFor(() => expect(noteOf(main)).toBeNull())
  h.resolve(reply(200, { installed: true, enabled: true, state: 'active' }))
})

test('58 GS.4: a click on the checked Switch sends {"enabled": false}, and the Switch is unchecked and Off at once with the turning-off status', async () => {
  const h = held()
  const { bff, main } = await loaded({ settings: ON, gatewayPut: h.answer })
  fireEvent.click(sw())
  expect(sw().checked).toBe(false)
  expect(main.querySelector('#settings-gateway-word')!.textContent).toBe('Off')
  expect(statusOf(main)).toBe(en('settings-gateway-turning-off'))
  await waitFor(() => expect(bff.to('PUT', PUT)).toHaveLength(1))
  expect(bff.to('PUT', PUT)[0]!.body).toEqual({ enabled: false })
  h.resolve(reply(200, { installed: true, enabled: false, state: 'inactive' }))
})

// ── GS.5: the read back ─────────────────────────────────────────────────

test('58 GS.5: a 200 with enabled true and active reads turned-on, and sends no further read', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await loaded({
    settings: OFF,
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'active' }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turned-on')),
  )
  const before = readsOf(bff)
  await tick(3000)
  expect(readsOf(bff), 'no read for a settled state').toBe(before)
})

test.each([
  [false, 'inactive'],
  [false, 'failed'],
])('58 GS.5: enabled %s with %s reads turned-off', async (enabled, state) => {
  const { main } = await loaded({
    settings: ON,
    gatewayPut: () => reply(200, { installed: true, enabled, state }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turned-off')),
  )
})

test.each([
  [true, 'failed'],
  [true, 'inactive'],
])(
  '58 GS.5: enabled %s with %s empties the status and shows the failed text in the alert',
  async (enabled, state) => {
    const { main } = await loaded({
      settings: OFF,
      gatewayPut: () => reply(200, { installed: true, enabled, state }),
    })
    fireEvent.click(sw())
    await waitFor(() =>
      expect(alertOf(main)?.textContent?.trim()).toBe(
        en('settings-gateway-failed'),
      ),
    )
    expect(alertOf(main)!.getAttribute('role')).toBe('alert')
    expect(statusOf(main)).toBe('')
  },
)

test('58 GS.5: an activating answer keeps the turning-on status and reads the settings once a second until active', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await loaded({
    settings: settingsSeq(
      OFF,
      body(true, 'activating'),
      body(true, 'activating'),
      ON,
    ),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turning-on')),
  )
  const start = readsOf(bff)
  await tick(1000)
  expect(readsOf(bff), 'one read a second').toBe(start + 1)
  expect(statusOf(main)).toBe(en('settings-gateway-turning-on'))
  await tick(1000)
  expect(readsOf(bff)).toBe(start + 2)
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turned-on')),
  )
})

test('58 GS.5: each follow-up read replaces enabled and state: a read of enabled false turns the Switch off', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { main } = await loaded({
    settings: settingsSeq(OFF, body(false, 'inactive')),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  fireEvent.click(sw())
  expect(sw().checked).toBe(true)
  await tick(1000)
  await waitFor(() => expect(sw().checked).toBe(false))
  expect(main.querySelector('#settings-gateway-word')!.textContent).toBe('Off')
  expect(statusOf(main)).toBe(en('settings-gateway-turned-off'))
})

test('58 GS.5: a transitional state read for ever ends at 60 s with the timeout text, and no read follows it', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await loaded({
    settings: settingsSeq(OFF, body(true, 'activating')),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turning-on')),
  )
  await tick(59_000)
  expect(statusOf(main), 'not yet at 59 s').toBe(
    en('settings-gateway-turning-on'),
  )
  await tick(1000)
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-timeout')),
  )
  const at = readsOf(bff)
  await tick(5000)
  expect(readsOf(bff), 'no read after the timeout').toBe(at)
})

test.each([
  ['a network failure', 'reject'],
  ['a 500', 'error'],
  ['a body that is not the settings', 'malformed'],
] as const)(
  '58 GS.5: a follow-up read with %s is silent, and the next tick reads again',
  async (_label, failure) => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const { bff, main } = await loaded({
      settings: settingsSeq(OFF, failure, ON),
      gatewayPut: () =>
        reply(200, { installed: true, enabled: true, state: 'activating' }),
    })
    fireEvent.click(sw())
    await tick(1000)
    expect(alertOf(main), 'no alert').toBeNull()
    expect(statusOf(main), 'still turning on').toBe(
      en('settings-gateway-turning-on'),
    )
    await tick(1000)
    expect(readsOf(bff)).toBe(3)
    await waitFor(() =>
      expect(statusOf(main)).toBe(en('settings-gateway-turned-on')),
    )
  },
)

test.each([401, 403])(
  '58 GS.5: a %s on a follow-up read ends the session and shows the sign-in page',
  async (status) => {
    vi.useFakeTimers({ shouldAdvanceTime: true })
    const key =
      status === 401 ? 'session-required' : 'session-not-administrator'
    let reads = 0
    const { main } = await loaded({
      settings: () => {
        reads += 1
        return reads === 1 ? reply(200, OFF) : reply(status, { key, args: [] })
      },
      gatewayPut: () =>
        reply(200, { installed: true, enabled: true, state: 'activating' }),
    })
    fireEvent.click(sw())
    await within(main).findByRole('heading', {
      level: 1,
      name: en('signin-title'),
    })
  },
)

test('58 GS.5: while the action runs the Switch is aria-disabled, and it is enabled again when the action ends', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { main } = await loaded({
    settings: settingsSeq(OFF, body(true, 'activating'), ON),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  sw().focus()
  fireEvent.click(sw())
  expect(sw().getAttribute('aria-disabled')).toBe('true')
  await tick(1000)
  expect(sw().getAttribute('aria-disabled'), 'still busy').toBe('true')
  await tick(1000)
  await waitFor(() => expect(sw().hasAttribute('aria-disabled')).toBe(false))
  expect(document.activeElement, 'the focus stays on the Switch').toBe(sw())
  expect(statusOf(main)).toBe(en('settings-gateway-turned-on'))
})

test('58 GS.5: when the action ends the focus stays where the user moved it, not on the Switch', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { main } = await loaded({
    settings: OFF,
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'active' }),
  })
  fireEvent.click(sw())
  const link = main.querySelector<HTMLElement>(
    'a#settings-gateway-address-change',
  )!
  link.focus()
  await waitFor(() =>
    expect(statusOf(main)).toBe(en('settings-gateway-turned-on')),
  )
  expect(document.activeElement).toBe(link)
})

// ── GS.6: failed as loaded ──────────────────────────────────────────────

test('58 GS.6: enabled and failed at arrival: the note reads the failed text as a plain paragraph, with no role', async () => {
  const { main } = await open({ settings: body(true, 'failed') })
  await within(main).findByText(en('settings-gateway-page-intro'))
  const note = noteOf(main)
  expect(note, 'the note').not.toBeNull()
  expect(note!.tagName).toBe('P')
  expect(note!.textContent?.trim()).toBe(en('settings-gateway-failed-note'))
  expect(note!.getAttribute('role'), 'no live role').toBeNull()
  expect(main.querySelector('[role="alert"]'), 'no alert').toBeNull()
})

test('58 GS.6: after an action of the page the failed text is in the alert only, never also in the note', async () => {
  const { main } = await loaded({
    settings: OFF,
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'failed' }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(alertOf(main)?.textContent?.trim()).toBe(
      en('settings-gateway-failed'),
    ),
  )
  expect(noteOf(main), 'no note').toBeNull()
  expect(
    main.textContent!.split(en('settings-gateway-failed')).length - 1,
  ).toBe(1)
})

// ── GS.7: changed outside the page ──────────────────────────────────────

test.each([
  [false, 'active', 'settings-gateway-started-by-hand'],
  [false, 'activating', 'settings-gateway-started-by-hand'],
  [true, 'inactive', 'settings-gateway-stopped-by-hand'],
])(
  '58 GS.7: enabled %s with state %s at arrival: the note reads %s',
  async (enabled, state, key) => {
    const { main } = await open({ settings: body(enabled, state) })
    await within(main).findByText(en('settings-gateway-page-intro'))
    expect(noteOf(main)?.textContent?.trim()).toBe(en(key))
  },
)

test.each([
  [true, 'active'],
  [false, 'inactive'],
])(
  '58 GS.7: enabled %s with state %s at arrival: no note is rendered',
  async (enabled, state) => {
    // The page read is the wait: the absence needs no Switch to hold.
    const { main } = await open({ settings: body(enabled, state) })
    await within(main).findByText(en('settings-gateway-page-intro'))
    expect(noteOf(main)).toBeNull()
  },
)

// ── GS.8: refusals ──────────────────────────────────────────────────────

test('58 GS.8: a 422 gateway-not-installed shows no alert, reads again and renders the not-installed paragraph', async () => {
  const { main } = await loaded({
    settings: settingsSeq(OFF, {
      ...SETTINGS,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    }),
    gatewayPut: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  fireEvent.click(sw())
  await within(main).findByText(en('settings-gateway-not-installed'))
  expect(
    main.querySelector('input#settings-gateway-switch'),
    'no Switch',
  ).toBeNull()
  expect(main.querySelector('dl'), 'no list').toBeNull()
  expect(main.querySelector('[role="alert"]'), 'no alert').toBeNull()
})

test('58 GS.8: a 422 gateway-not-installed moves the focus to the not-installed paragraph, not to body', async () => {
  const { main } = await loaded({
    settings: settingsSeq(OFF, {
      ...SETTINGS,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    }),
    gatewayPut: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  fireEvent.click(sw())
  const p = await within(main).findByText(en('settings-gateway-not-installed'))
  await waitFor(() => expect(document.activeElement).toBe(p))
  expect(p.getAttribute('tabindex')).toBe('-1')
})

test.each([
  [
    '502 client-service-failed',
    502,
    'client-service-failed',
    'settings-gateway-service-failed',
  ],
  [
    '503 client-unavailable',
    503,
    'client-unavailable',
    'api-client-unavailable',
  ],
  ['422 with another key', 422, 'settings-malformed', 'api-other'],
  ['a 500 with no key', 500, undefined, 'request-failed'],
])(
  '58 GS.8: a refusal of %s puts the Switch back to the last read, keeps the focus on it and shows its text in the alert',
  async (_label, status, key, text) => {
    const { main } = await loaded({
      settings: OFF,
      gatewayPut: () =>
        reply(status, key === undefined ? {} : { key, args: [] }),
    })
    sw().focus()
    fireEvent.click(sw())
    await waitFor(() => expect(alertOf(main)).not.toBeNull())
    expect(sw().checked, 'put back').toBe(false)
    expect(main.querySelector('#settings-gateway-word')!.textContent).toBe(
      'Off',
    )
    expect(sw().hasAttribute('aria-disabled'), 'enabled').toBe(false)
    expect(document.activeElement).toBe(sw())
    expect(statusOf(main)).toBe('')
    const expected =
      text === 'api-other' ? en('api-other', 'settings-malformed') : en(text)
    expect(alertOf(main)!.textContent?.trim()).toBe(expected)
    expect(alertOf(main)!.getAttribute('role')).toBe('alert')
  },
)

test('58 GS.8: a network failure of the write is request-failed and puts the Switch back', async () => {
  const { main } = await loaded({
    settings: OFF,
    gatewayPut: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(alertOf(main)?.textContent?.trim()).toBe(en('request-failed')),
  )
  expect(sw().checked).toBe(false)
})

test('58 GS.8: a 504 client-timeout shows write-timeout, then one read sets the Switch from what the manager holds', async () => {
  const { bff, main } = await loaded({
    settings: settingsSeq(OFF, ON),
    gatewayPut: () => reply(504, { key: 'client-timeout', args: [] }),
  })
  fireEvent.click(sw())
  await waitFor(() =>
    expect(alertOf(main)?.textContent?.trim()).toBe(en('write-timeout')),
  )
  await waitFor(() => expect(sw().checked).toBe(true))
  expect(readsOf(bff), 'one read after the refusal').toBe(2)
  expect(main.querySelector('#settings-gateway-word')!.textContent).toBe('On')
})

test.each([401, 403])(
  '58 GS.8: a %s on the write ends the session and shows the sign-in page',
  async (status) => {
    const key =
      status === 401 ? 'session-required' : 'session-not-administrator'
    const { main } = await loaded({
      settings: OFF,
      gatewayPut: () => reply(status, { key, args: [] }),
    })
    fireEvent.click(sw())
    await within(main).findByRole('heading', {
      level: 1,
      name: en('signin-title'),
    })
  },
)

test('58 GS.8: a write held past 120 s shows request-failed and puts the Switch back; not at 119 s', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const h = held()
  const { main } = await loaded({ settings: OFF, gatewayPut: h.answer })
  fireEvent.click(sw())
  await tick(119_000)
  expect(alertOf(main), 'not yet').toBeNull()
  await tick(1000)
  await waitFor(() =>
    expect(alertOf(main)?.textContent?.trim()).toBe(en('request-failed')),
  )
  expect(sw().checked).toBe(false)
})

// ── GS.9: what On exposes ───────────────────────────────────────────────

test.each([
  ['127.0.0.1:23600', 'local'],
  ['[::1]:23600', 'local'],
  ['0.0.0.0:23600', 'network'],
  ['192.168.1.5:23600', 'network'],
  [null, 'none'],
])(
  '58 GS.9: the address %s before the click shows the %s line after the dl and no other exposure line',
  async (address, kind) => {
    const { main } = await loaded({
      settings: settingsWith({
        'gateway.listen': { value: address, effective: address },
      }),
    })
    const dl = main.querySelector('dl.assets')!
    const next = dl.nextElementSibling
    const local = en('instance-address-local')
    const net = en('settings-gateway-network')
    if (kind === 'local') {
      expect(next?.textContent?.trim()).toBe(local)
    } else if (kind === 'network') {
      expect(next?.tagName).toBe('P')
      expect(next?.classList.contains('intro')).toBe(true)
      expect(next?.textContent?.trim()).toBe(net)
    }
    const text = main.textContent ?? ''
    expect(text.includes(local), 'the local line').toBe(kind === 'local')
    expect(text.includes(net), 'the network line').toBe(kind === 'network')
  },
)

// Amended by brief 61 (GK2a, criterion GK.1): the keys line that pointed at the
// shell is replaced by the API keys card (61a's file pins the card). The
// literal is the shell command the line named; the key is no longer in EN.
test('58 GS.9 (amended by 61 GK.1): the keys line is gone: no p.intro names the shell command', async () => {
  const { main } = await loaded()
  expect(main.textContent ?? '').not.toContain('pai key create')
  expect(main.querySelectorAll('p.intro code')).toHaveLength(0)
})

// ── GS.10: not installed ────────────────────────────────────────────────

// Amended by brief 61 (GK2a, criterion GK.1): the keys line's key leaves EN, so
// the absence is pinned by literals: no keys card, no shell command on the page.
test('58 GS.10 (amended by 61 GK.1): not installed has no Switch, hint, status, list, keys card or keys line', async () => {
  const { main } = await loadedNotInstalled({
    settings: {
      ...SETTINGS,
      gateway: { installed: false, enabled: true, state: 'active' },
    },
  })
  expect(main.querySelector('input#settings-gateway-switch')).toBeNull()
  expect(main.querySelector('#settings-gateway-hint')).toBeNull()
  expect(main.querySelector('#settings-gateway-status')).toBeNull()
  expect(main.querySelector('dl')).toBeNull()
  expect(main.querySelector('#gateway-keys'), 'no keys card').toBeNull()
  expect(main.textContent ?? '', 'no shell command').not.toContain(
    'pai key create',
  )
})

// ── GS.11: keyboard order and the screen reader ─────────────────────────

test('58 GS.11 (amended by 60 CU.4, 61 GK.6): in the tab order the Switch comes first, then Change on Network, then the Copy button, then the keys opener, and nothing else on the page', async () => {
  const { main } = await loaded({ gatewayKeys: () => reply(200, { keys: [] }) })
  await within(main).findByText(en('gateway-keys-empty'))
  const focusable = Array.from(
    main.querySelectorAll('a, button, input, select, textarea, [tabindex]'),
  ).filter((el) => el.getAttribute('tabindex') !== '-1')
  expect(focusable.map((el) => el.id)).toEqual([
    'settings-gateway-switch',
    'settings-gateway-address-change',
    'settings-gateway-client-url-copy',
    'gateway-keys-new',
  ])
})

test('58 GS.11 (amended by 60 CU.1, 61 GK.1, 63 SL.1): the state beside the Switch is not a live region: the status lines speak, and the alert when it has text', async () => {
  const { main } = await loaded()
  const state = main.querySelector('#settings-gateway-state')!
  expect(state.hasAttribute('aria-live'), 'no aria-live').toBe(false)
  expect(state.getAttribute('role'), 'no role').toBeNull()
  // The stale-state region (63 SL.1) has no id: it is named by its class.
  const live = Array.from(
    main.querySelectorAll('[aria-live], [role="status"], [role="alert"]'),
  ).map((el) => el.id || el.className)
  expect(live).toEqual([
    'stale-state',
    'settings-gateway-status',
    'settings-gateway-client-url-status',
    'gateway-keys-status',
  ])
})

// ── GS.12: layout as written (the rules are read as text) ───────────────

test('58 GS.12: index.css lays div.gateway-switch out as a wrapping flex row, centred, with the two gaps', () => {
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const m = /(^|\})\s*\.gateway-switch\s*\{([^}]*)\}/.exec(css)
  expect(m, 'a .gateway-switch rule').not.toBeNull()
  const decls = m![2]!
    .split(';')
    .map((d) => d.trim().replace(/\s+/g, ' '))
    .filter(Boolean)
  expect(decls).toEqual(
    expect.arrayContaining([
      'display: flex',
      'flex-wrap: wrap',
      'align-items: center',
      'gap: var(--space-2) var(--space-4)',
    ]),
  )
})

// ── Address row: the facts list and the link ────────────────────────────

test('58 GS.1 (amended by 60 CU.1): the dl keeps Source, Address and Client base URL, and the Address row holds the value and a Change on Network link', async () => {
  const { main } = await loaded()
  const dl = main.querySelector('dl.assets')!
  expect(
    Array.from(dl.querySelectorAll('dt')).map((dt) => dt.textContent?.trim()),
  ).toEqual([en('settings-source'), en('settings-address'), 'Client base URL'])
  const dds = Array.from(dl.querySelectorAll('dd'))
  expect(dds.length, 'source, address value, link, client base URL').toBe(4)
  expect(dds[1]!.textContent?.trim()).toBe('10.1.2.3:23600')
  expect(
    dds[3]!.querySelector('span#settings-gateway-client-url'),
  ).not.toBeNull()
  const link = dds[2]!.querySelector('a')!
  expect(link.id).toBe('settings-gateway-address-change')
  expect(link.getAttribute('href')).toBe('#/settings/network')
  expect(link.textContent?.trim()).toBe(en('settings-gateway-address-change'))
})

test("58 GS.1: Source keeps reading this node's manager", async () => {
  const { main } = await loaded()
  const source = Array.from(main.querySelectorAll('dl.assets dd'))[0]!
  expect(source.textContent?.trim()).toBe(en('settings-gateway-source-manager'))
})

test('58 GS.1: activating Change on Network opens the Network page', async () => {
  const { main } = await loaded()
  fireEvent.click(main.querySelector('a#settings-gateway-address-change')!)
  // jsdom applies the fragment navigation in a queued task: the test ends only
  // once the Network page has rendered, so that task cannot re-set the hash
  // inside the next test's App.
  await within(screen.getByRole('main')).findByRole('heading', {
    level: 1,
    name: en('settings-network-title'),
  })
  expect(window.location.hash).toBe('#/settings/network')
})

// ── GS.5: the read back, bounded and single-flight (review of NS7c) ──────

/** The fake clock of the page's read-back: setImmediate and the microtask
 * queue stay real, so fetch's Response bodies are read as usual. No
 * shouldAdvanceTime: every advance is exact. */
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

/** Lets the pending fetch answers of the page settle, on the real queue. */
async function settle() {
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

test('58 GS.5 bound: the timeout text shows at exactly 60 000 ms after the 200, and not at 59 999 ms', async () => {
  const { main } = await loaded({
    settings: settingsSeq(OFF, body(true, 'activating')),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  exactClock()
  fireEvent.click(sw())
  await settle()
  await tick(59_999)
  expect(statusOf(main), 'not yet at 59 999 ms').toBe(
    en('settings-gateway-turning-on'),
  )
  await tick(1)
  expect(statusOf(main), 'at 60 000 ms').toBe(en('settings-gateway-timeout'))
})

test('58 GS.5 reads: while one read-back GET is pending, the ticks start no second GET', async () => {
  const h = held()
  let n = 0
  const { bff } = await loaded({
    settings: () => {
      n += 1
      if (n === 1) return reply(200, OFF)
      if (n === 2) return h.answer()
      return reply(200, body(true, 'activating'))
    },
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  exactClock()
  fireEvent.click(sw())
  await settle()
  await tick(950)
  expect(readsOf(bff), 'the first tick starts one read').toBe(2)
  await tick(950 * 5)
  expect(readsOf(bff), 'no second read while the first is pending').toBe(2)
  h.resolve(reply(200, body(true, 'activating')))
  await settle()
  await tick(950)
  expect(readsOf(bff), 'the next read starts once the first answered').toBe(3)
})

test('58 GS.5 late read: a read answered after the 60 s limit neither replaces the timeout nor sets the Switch (amended by 62 GE.1)', async () => {
  const h = held()
  let n = 0
  const { bff, main } = await loaded({
    settings: () => {
      n += 1
      if (n === 1) return reply(200, OFF)
      // Every read after the first waits on the same held answer, so the one
      // in flight at the limit is the only read that can land late.
      return h.answer()
    },
    // The state the page shows at the limit (activating), so the first poll
    // read after the window changes nothing.
    gatewayEnabled: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  exactClock()
  fireEvent.click(sw())
  await settle()
  // Advance until the timeout shows, bounded at 62 s: this test is about the
  // read that lands after the limit, not about when the limit shows (the bound
  // test above pins that).
  for (
    let t = 0;
    t < 62_000 && statusOf(main) !== en('settings-gateway-timeout');
    t += 100
  )
    await tick(100)
  expect(statusOf(main), 'the timeout shows by 62 s').toBe(
    en('settings-gateway-timeout'),
  )
  h.resolve(reply(200, body(false, 'inactive')))
  await settle()
  // Brief 59 GL.10 (amended 2026-12-10): the poll resumes 5 s after the limit,
  // so the late read lands nowhere in the window before that first poll read.
  await tick(4000)
  expect(statusOf(main), 'the late answer does not replace the timeout').toBe(
    en('settings-gateway-timeout'),
  )
  expect(sw().checked, 'the late answer does not set the Switch').toBe(true)
  // 62 GE.1: the one read of the session is the nav's, sent on arrival.
  expect(
    bff.to('GET', '/api/gateway/enabled'),
    'only the nav read before 65 s, no poll read',
  ).toHaveLength(1)
  // After the window the poll answers the state the page shows, so nothing moves.
  await tick(5000)
  expect(statusOf(main), 'the first poll read changes nothing').toBe(
    en('settings-gateway-timeout'),
  )
  expect(sw().checked, 'the first poll read keeps the Switch').toBe(true)
})

test('58 GS.5 sign-out: a 401 on a read-back read stops the reads', async () => {
  let n = 0
  const { bff } = await loaded({
    settings: () => {
      n += 1
      if (n === 1) return reply(200, OFF)
      if (n === 2) return reply(200, body(true, 'activating'))
      return reply(401, { key: 'session-required', args: [] })
    },
    gatewayPut: () =>
      reply(200, { installed: true, enabled: true, state: 'activating' }),
  })
  exactClock()
  fireEvent.click(sw())
  await settle()
  await tick(950)
  await tick(950)
  await settle()
  expect(n, 'the 401 answered').toBe(3)
  const at = readsOf(bff)
  await tick(5000)
  expect(readsOf(bff), 'no read after the sign-out').toBe(at)
})

// ── GS.2, GS.9, GS.12: the designer's review of NS7c ─────────────────────

/** The body of the top-level rule whose selector is `sel`, or null. */
function ruleBody(css: string, sel: string): string | null {
  const m = new RegExp(`(^|\\})\\s*${sel}\\s*\\{([^}]*)\\}`).exec(css)
  return m ? m[2]! : null
}

/** The body of the at-rule whose header is `header`, by brace matching. */
function atRuleBodies(css: string, header: string): string[] {
  const out: string[] = []
  let at = css.indexOf(header)
  while (at !== -1) {
    const open = css.indexOf('{', at)
    let depth = 0
    let end = open
    for (let i = open; i < css.length; i++) {
      if (css[i] === '{') depth += 1
      else if (css[i] === '}') {
        depth -= 1
        if (depth === 0) {
          end = i
          break
        }
      }
    }
    out.push(css.slice(open + 1, end))
    at = css.indexOf(header, end)
  }
  return out
}

const sheet = () => readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

test('58 GS.2: the state span after the Switch is read in line order: no aria-hidden on it, only the shape inside is hidden', async () => {
  const { main } = await loaded()
  const state = main.querySelector('#settings-gateway-state')!
  expect(state.hasAttribute('aria-hidden')).toBe(false)
  expect(state.querySelector('.shape')?.getAttribute('aria-hidden')).toBe(
    'true',
  )
})

test("58 GS.3: the alert after a refused write has the save-alert class, as Network's alert does", async () => {
  const { main } = await loaded({
    settings: OFF,
    gatewayPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  fireEvent.click(sw())
  const alert = await waitFor(() => {
    const el = alertOf(main)
    expect(el, 'the alert').not.toBeNull()
    return el!
  })
  expect(alert.classList.contains('save-alert')).toBe(true)
})

test('58 GS.1: the hint is a p with the intro class, as the page intro is', async () => {
  const { main } = await loaded()
  expect(
    main.querySelector('#settings-gateway-hint')!.classList.contains('intro'),
  ).toBe(true)
})

test('58 GS.12: the sheet gives .gateway-switch a margin-bottom of --space-2', () => {
  const body = ruleBody(sheet(), '\\.gateway-switch')
  expect(body, 'a .gateway-switch rule').not.toBeNull()
  expect(
    body!
      .split(';')
      .map((d) => d.trim().replace(/\s+/g, ' '))
      .filter(Boolean),
  ).toContain('margin-bottom: var(--space-2)')
})

test('58 GS.9: at 45em and up the sheet puts .assets dd + dd in the value column (grid-column: 2)', () => {
  const blocks = atRuleBodies(sheet(), '@media (min-width: 45em)')
  const rule = blocks
    .map((b) => ruleBody(` ${b}`, '\\.assets dd \\+ dd'))
    .find((b) => b !== null)
  expect(rule, 'a .assets dd + dd rule inside the 45em query').toBeDefined()
  expect(rule!.replace(/\s+/g, ' ')).toContain('grid-column: 2')
})

test('58 GS.9: the keys command is a box that wraps inside the page at 320 px: .intro code is inline-block, max-width 100%, overflow-wrap anywhere, and not nowrap', () => {
  const body = ruleBody(sheet(), '\\.intro code')
  expect(body, 'a .intro code rule').not.toBeNull()
  const decls = body!
    .split(';')
    .map((d) => d.trim().replace(/\s+/g, ' '))
    .filter(Boolean)
  expect(decls, 'the box and its wrapping').toEqual(
    expect.arrayContaining([
      'display: inline-block',
      'max-width: 100%',
      'overflow-wrap: anywhere',
    ]),
  )
  expect(
    decls.some((d) => d.startsWith('white-space')),
    'no white-space',
  ).toBe(false)
})
