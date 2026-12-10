// fe/src/SettingsGatewayLive59.test.tsx
// Brief 59 (fe/briefs/59-gateway-live-state.md), slice GL2: the Settings > Gateway
// page follows the gateway's state while it is shown. "59 GL.n" is the brief's
// criterion n. The poll is GET /api/gateway/enabled; the read-back after a click
// stays GET /api/settings (brief 58 GS.5). Every advance of the fake clock is
// exact (no waitFor against a timer): `step` moves in 500 ms slices, and settles
// the answers on the real queue between them.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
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
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const SETTINGS_READ = '/api/settings'
const POLL = '/api/gateway/enabled'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Unit = { installed: boolean; enabled: boolean; state: string }

/** One poll answer: a unit, or a failure of one kind (GL.7, GL.8). */
type Poll =
  | Unit
  | 'reject'
  | 'error'
  | 'malformed'
  | 'unavailable'
  | 'timeout'
  | 'unauthorized'
  | 'forbidden'

const unit = (enabled: boolean, state: string): Unit => ({
  installed: true,
  enabled,
  state,
})

/** The settings body with the gateway's unit at `enabled` and `state`. */
const body = (enabled: boolean, state: string): SettingsBody => ({
  ...SETTINGS,
  gateway: { installed: true, enabled, state },
})

const OFF = body(false, 'inactive')
const ON = body(true, 'active')

/** GET /api/gateway/enabled answers `seq` in turn; the last one again after. */
function pollsSeq(...seq: Poll[]) {
  let i = 0
  return () => {
    const r = seq[Math.min(i, seq.length - 1)]!
    i += 1
    if (r === 'reject') return Promise.reject(new TypeError('Failed to fetch'))
    if (r === 'error')
      return Promise.resolve(reply(500, { key: 'client-failed', args: [] }))
    if (r === 'malformed') return Promise.resolve(reply(200, {}))
    if (r === 'unavailable')
      return Promise.resolve(
        reply(503, { key: 'client-unavailable', args: [] }),
      )
    if (r === 'timeout')
      return Promise.resolve(reply(504, { key: 'client-timeout', args: [] }))
    if (r === 'unauthorized')
      return Promise.resolve(reply(401, { key: 'session-required', args: [] }))
    if (r === 'forbidden')
      return Promise.resolve(
        reply(403, { key: 'session-not-administrator', args: [] }),
      )
    return Promise.resolve(reply(200, r))
  }
}

/** The fake clock: only the timers the page uses; fetch's streams stay real. */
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
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

/** Advances the fake clock by `ms` in 500 ms slices, settling each one. */
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    const d = Math.min(500, left)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(d)
    })
    await settle()
  }
}

/** Renders the app, signs in, moves to the Gateway page on the fake clock. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: OFF, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // 62 GE.1: the session's one read is the nav's, sent before any page's poll
  // (the harness answers it with `navGateway`, not with the poll sequence).
  await quiet(bff)
  expect(
    bff.to('GET', '/api/gateway/enabled'),
    'the nav read of the gateway came first',
  ).toHaveLength(1)
  exactClock()
  navigate(HASH)
  for (let i = 0; i < 10; i++) await settle()
  return { bff, main: screen.getByRole('main') }
}

const sw = (): HTMLInputElement =>
  screen.getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement

const main = () => screen.getByRole('main')

const statusOf = (): string =>
  main().querySelector('#settings-gateway-status')?.textContent?.trim() ?? ''

const alertOf = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('#settings-gateway-alert')

const noteOf = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('#settings-gateway-note')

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

const settingsReadsOf = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', SETTINGS_READ).length

/** The Switch's word and the state beside it, as the page shows them. */
const wordOf = (): string =>
  main().querySelector('#settings-gateway-word')?.textContent?.trim() ?? ''
const stateOf = (): string =>
  main().querySelector('#settings-gateway-state')?.textContent?.trim() ?? ''

/** Moves the focus to `el` and tells the page nothing else. */
function focusOn(el: HTMLElement) {
  act(() => {
    el.focus()
  })
}

/** The tab becomes hidden or visible (GL.2): the property and the event. */
function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

// ── GL.1: the poll ──────────────────────────────────────────────────────

test('59 GL.1: with the gateway installed at arrival, the first poll read comes 5 s after the arrival answer, not before (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(4999)
  expect(pollsOf(bff), 'not yet at 4 999 ms').toBe(0)
  await step(1)
  expect(pollsOf(bff), 'at 5 000 ms').toBe(1)
})

test('59 GL.1: each poll read comes 5 s after the previous answer: reads at 5, 10 and 15 s (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(5000)
  expect(pollsOf(bff)).toBe(1)
  await step(5000)
  expect(pollsOf(bff)).toBe(2)
  await step(5000)
  expect(pollsOf(bff)).toBe(3)
})

test('59 GL.1: a read held 7 s moves the next one to 5 s after its answer, at 17 s (amended by 62 GE.1)', async () => {
  const h = held()
  let n = 0
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: () => {
      n += 1
      return n === 1 ? h.answer() : reply(200, unit(false, 'inactive'))
    },
  })
  await step(5000)
  await step(7000)
  expect(pollsOf(bff), 'the held read is the only one').toBe(1)
  h.resolve(reply(200, unit(false, 'inactive')))
  await settle()
  await step(4999)
  expect(pollsOf(bff), 'not yet at 16 999 ms').toBe(1)
  await step(1)
  expect(pollsOf(bff), 'at 17 000 ms').toBe(2)
})

test('59 GL.1: no poll read is sent while one is still in flight, however long it is held (amended by 62 GE.1)', async () => {
  const h = held()
  let n = 0
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: () => {
      n += 1
      return n === 1 ? h.answer() : reply(200, unit(false, 'inactive'))
    },
  })
  await step(5000)
  await step(60_000)
  expect(pollsOf(bff), 'one read, still pending').toBe(1)
  h.resolve(reply(200, unit(false, 'inactive')))
  await settle()
})

test('59 GL.1: the poll never reads GET /api/settings: the arrival read is the only one', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(15_000)
  expect(settingsReadsOf(bff)).toBe(1)
})

test('59 GL.1: a gateway not installed at arrival is never polled (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: {
      ...SETTINGS,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    },
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(20_000)
  expect(pollsOf(bff)).toBe(0)
})

test('59 GL.1: leaving the page clears the poll: no read follows the unmount (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(2000)
  navigate('#/')
  await settle()
  await step(20_000)
  expect(pollsOf(bff)).toBe(0)
})

// ── GL.2: the hidden tab ────────────────────────────────────────────────

test('59 GL.2: while the tab is hidden no poll read is sent, though the tick falls (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(3000)
  showTab('hidden')
  await step(20_000)
  expect(pollsOf(bff)).toBe(0)
})

test('59 GL.2: on return to visible one read goes at once, and the cadence counts from its answer (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(3000)
  showTab('hidden')
  await step(20_000)
  showTab('visible')
  await settle()
  expect(pollsOf(bff), 'the read on return, at 23 s').toBe(1)
  await step(4999)
  expect(pollsOf(bff), 'not yet at 27 999 ms').toBe(1)
  await step(1)
  expect(pollsOf(bff), 'the next at 28 s').toBe(2)
})

// ── GL.3: paused during an action ───────────────────────────────────────

test('59 GL.3: from the click until the action ends no poll read is sent; the next one comes 5 s after it ends (amended by 62 GE.1)', async () => {
  let settings = 0
  const { bff } = await open({
    settings: () => {
      settings += 1
      return settings === 1 ? reply(200, OFF) : reply(200, ON)
    },
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
    gatewayPut: () => reply(200, unit(true, 'activating')),
  })
  await step(2000)
  fireEvent.click(sw())
  await step(4000)
  expect(statusOf(), 'the action ended').toBe(en('settings-gateway-turned-on'))
  expect(pollsOf(bff), 'no poll while the action ran, at 6 s').toBe(0)
  await step(2000)
  expect(pollsOf(bff), 'the next poll 5 s after the end, at 8 s').toBe(1)
})

test('59 GL.3: a poll read already in flight at the click changes nothing when it answers (amended by 62 GE.1)', async () => {
  const poll = held()
  const put = held()
  let p = 0
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: () => {
      p += 1
      return poll.answer()
    },
    gatewayPut: put.answer,
  })
  await step(5000)
  expect(pollsOf(bff), 'the poll is in flight').toBe(1)
  fireEvent.click(sw())
  await settle()
  poll.resolve(reply(200, unit(false, 'inactive')))
  await settle()
  expect(sw().checked, 'the answer does not turn the Switch off').toBe(true)
  expect(statusOf(), 'still turning on').toBe(en('settings-gateway-turning-on'))
  put.resolve(reply(200, unit(true, 'active')))
  await settle()
  expect(p).toBe(1)
  expect(statusOf()).toBe(en('settings-gateway-turned-on'))
})

// ── GL.4: an answer updates the page ────────────────────────────────────

test('59 GL.4: a poll answer sets the Switch, its word and the state at once', async () => {
  await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'activating')),
  })
  await step(5000)
  expect(sw().checked).toBe(true)
  expect(wordOf()).toBe(en('instances-boot-on'))
  expect(stateOf()).toBe(en('instance-state-activating'))
})

test('59 GL.4: a poll answer of active reads Running', async () => {
  await open({ settings: OFF, gatewayEnabled: pollsSeq(unit(true, 'active')) })
  await step(5000)
  expect(stateOf()).toBe(en('instance-state-active'))
})

test('59 GL.4: the focus stays on the link when a poll answer moves the Switch', async () => {
  const { main: m } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
  })
  const link = m.querySelector<HTMLElement>(
    'a#settings-gateway-address-change',
  )!
  focusOn(link)
  await step(5000)
  expect(document.activeElement).toBe(link)
})

test('59 GL.4: the Switch is not aria-disabled after a poll answer, focused or not', async () => {
  await open({ settings: OFF, gatewayEnabled: pollsSeq(unit(true, 'active')) })
  focusOn(sw())
  await step(5000)
  expect(sw().hasAttribute('aria-disabled')).toBe(false)
  expect(sw().disabled).toBe(false)
  expect(document.activeElement).toBe(sw())
})

test('59 GL.4: a poll answer carries no address or source, so the arrival ones stay', async () => {
  const { main: m } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
  })
  const before = Array.from(m.querySelectorAll('dl.assets dd')).map((dd) =>
    dd.textContent?.trim(),
  )
  await step(5000)
  const after = Array.from(main().querySelectorAll('dl.assets dd')).map((dd) =>
    dd.textContent?.trim(),
  )
  expect(after).toEqual(before)
})

// ── GL.5: what is said ──────────────────────────────────────────────────

test('59 GL.5: from On, a poll of activating then active says nothing', async () => {
  await open({
    settings: ON,
    gatewayEnabled: pollsSeq(unit(true, 'activating'), unit(true, 'active')),
  })
  await step(5000)
  expect(statusOf()).toBe('')
  await step(5000)
  expect(statusOf()).toBe('')
})

test('59 GL.5: a poll of failed from On says the State changed sentence with On and Failed', async () => {
  await open({ settings: ON, gatewayEnabled: pollsSeq(unit(true, 'failed')) })
  await step(5000)
  expect(statusOf()).toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-on'),
      en('instance-state-failed'),
    ),
  )
})

test('59 GL.5: from Off, a poll of active says the State changed sentence with Off and Running', async () => {
  await open({ settings: OFF, gatewayEnabled: pollsSeq(unit(false, 'active')) })
  await step(5000)
  expect(statusOf()).toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-off'),
      en('instance-state-active'),
    ),
  )
})

test('59 GL.5: a poll of the same settled pair as the last one says nothing (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
  })
  await step(5000)
  expect(pollsOf(bff), 'the poll ran').toBe(1)
  expect(statusOf()).toBe('')
})

test('59 GL.5: after a click that ended turned-on, a poll of the same pair keeps the turned-on sentence (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
    gatewayPut: () => reply(200, unit(true, 'active')),
  })
  fireEvent.click(sw())
  await settle()
  expect(statusOf()).toBe(en('settings-gateway-turned-on'))
  await step(5000)
  expect(pollsOf(bff), 'the poll ran').toBe(1)
  expect(statusOf()).toBe(en('settings-gateway-turned-on'))
})

test('59 GL.5: a settled change seen by the poll clears an earlier alert', async () => {
  await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
    gatewayPut: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await step(1000)
  fireEvent.click(sw())
  await settle()
  expect(alertOf()?.textContent?.trim()).toBe(en('api-client-unavailable'))
  // The refusal ends the action at 1 s, so the next poll is 5 s later, at 6 s
  // (59 GL.3, amended 2026-12-10 from 4 s).
  await step(5000)
  expect(alertOf(), 'the alert is cleared').toBeNull()
  expect(statusOf()).toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-on'),
      en('instance-state-active'),
    ),
  )
})

test('59 GL.5: the state beside the Switch and the note take no live role', async () => {
  await open({ settings: body(false, 'active') })
  const state = main().querySelector('#settings-gateway-state')!
  const note = noteOf()!
  expect(state.getAttribute('role')).toBeNull()
  expect(state.hasAttribute('aria-live')).toBe(false)
  expect(note.getAttribute('role')).toBeNull()
  expect(note.hasAttribute('aria-live')).toBe(false)
})

// ── GL.6: the notes follow the poll ─────────────────────────────────────

test('59 GL.6: a poll of failed under an On switch shows the failed note as a plain paragraph', async () => {
  await open({ settings: ON, gatewayEnabled: pollsSeq(unit(true, 'failed')) })
  await step(5000)
  const note = noteOf()!
  expect(note.tagName).toBe('P')
  expect(note.getAttribute('role')).toBeNull()
  expect(note.textContent?.trim()).toBe(en('settings-gateway-failed-note'))
})

test('59 GL.6: a poll of active under an Off switch shows the started-by-hand note', async () => {
  await open({ settings: OFF, gatewayEnabled: pollsSeq(unit(false, 'active')) })
  await step(5000)
  expect(noteOf()?.textContent?.trim()).toBe(
    en('settings-gateway-started-by-hand'),
  )
})

test('59 GL.6: a poll of inactive under an On switch shows the stopped-by-hand note', async () => {
  await open({ settings: ON, gatewayEnabled: pollsSeq(unit(true, 'inactive')) })
  await step(5000)
  expect(noteOf()?.textContent?.trim()).toBe(
    en('settings-gateway-stopped-by-hand'),
  )
})

test('59 GL.6: a later poll of inactive under an Off switch clears the started-by-hand note', async () => {
  await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'active'), unit(false, 'inactive')),
  })
  await step(5000)
  expect(noteOf()).not.toBeNull()
  await step(5000)
  expect(noteOf(), 'no note').toBeNull()
})

// ── GL.7: a failed poll read ────────────────────────────────────────────

test.each([
  ['a network failure', 'reject'],
  ['a 500', 'error'],
  ['a 503 client-unavailable', 'unavailable'],
  ['a 504 client-timeout', 'timeout'],
  ['a 200 that is not the unit', 'malformed'],
] as const)(
  '59 GL.7: a failed poll read (%s) changes nothing and says nothing; the next read goes 5 s later (amended by 62 GE.1)',
  async (_label, failure) => {
    const { bff } = await open({
      settings: ON,
      gatewayEnabled: pollsSeq(failure, unit(true, 'active')),
    })
    await step(5000)
    expect(pollsOf(bff)).toBe(1)
    expect(sw().checked, 'the Switch unchanged').toBe(true)
    expect(stateOf()).toBe(en('instance-state-active'))
    expect(statusOf(), 'no status').toBe('')
    expect(alertOf(), 'no alert').toBeNull()
    expect(noteOf(), 'no note').toBeNull()
    await step(5000)
    expect(pollsOf(bff), 'the next read at 10 s').toBe(2)
  },
)

// ── GL.8: the session ───────────────────────────────────────────────────

test('59 GL.8: a poll 401 ends the session on the sign-in page with the session-ended text, and no later read (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq(unit(true, 'active'), 'unauthorized'),
  })
  await step(10_000)
  expect(main().querySelector('h1')?.textContent).toBe(en('signin-title'))
  expect(main().textContent).toContain(en('signin-session-ended'))
  const at = pollsOf(bff)
  await step(5000)
  expect(pollsOf(bff), 'no read after the sign-out').toBe(at)
})

test('59 GL.8: a poll 403 ends the session on the sign-in page with the revoked text', async () => {
  await open({
    settings: ON,
    gatewayEnabled: pollsSeq('forbidden'),
  })
  await step(5000)
  expect(main().querySelector('h1')?.textContent).toBe(en('signin-title'))
  expect(main().textContent).toContain(en('session-revoked'))
})

// ── GL.9: the gateway uninstalled ───────────────────────────────────────

test('59 GL.9: a poll of installed false renders the not-installed view and stops the poll (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq({
      installed: false,
      enabled: false,
      state: 'inactive',
    }),
  })
  await step(5000)
  expect(main().querySelector('input#settings-gateway-switch')).toBeNull()
  expect(main().querySelector('dl')).toBeNull()
  expect(main().textContent).toContain(en('settings-gateway-not-installed'))
  await step(20_000)
  expect(pollsOf(bff), 'the poll stopped').toBe(1)
})

test('59 GL.9: with the focus on the Switch, the not-installed paragraph takes it when the view removes the Switch', async () => {
  await open({
    settings: ON,
    gatewayEnabled: pollsSeq({
      installed: false,
      enabled: false,
      state: 'inactive',
    }),
  })
  focusOn(sw())
  await step(5000)
  const p = screen.getByText(en('settings-gateway-not-installed'))
  expect(p.getAttribute('tabindex')).toBe('-1')
  expect(document.activeElement).toBe(p)
})

test('59 GL.9: with the focus on Change on Network, the not-installed paragraph takes it when the view removes the link', async () => {
  const { main: m } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq({
      installed: false,
      enabled: false,
      state: 'inactive',
    }),
  })
  focusOn(m.querySelector<HTMLElement>('a#settings-gateway-address-change')!)
  await step(5000)
  const p = screen.getByText(en('settings-gateway-not-installed'))
  expect(document.activeElement).toBe(p)
})

test('59 GL.9: with the focus on the heading, the focus stays there when the view changes', async () => {
  const { main: m } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq({
      installed: false,
      enabled: false,
      state: 'inactive',
    }),
  })
  const h1 = m.querySelector<HTMLElement>('h1')!
  focusOn(h1)
  await step(5000)
  expect(document.activeElement).toBe(h1)
})

// ── GL.10: the timeout ──────────────────────────────────────────────────

test('59 GL.10: after the timeout the poll resumes, and the settled state it sees is said', async () => {
  let settings = 0
  await open({
    settings: () => {
      settings += 1
      return settings === 1
        ? reply(200, OFF)
        : reply(200, body(true, 'activating'))
    },
    gatewayEnabled: pollsSeq(unit(true, 'active')),
    gatewayPut: () => reply(200, unit(true, 'activating')),
  })
  fireEvent.click(sw())
  await step(60_000)
  expect(statusOf()).toBe(en('settings-gateway-timeout'))
  await step(5000)
  expect(statusOf()).toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-on'),
      en('instance-state-active'),
    ),
  )
})

// ── GL2 review: the poll and the gone view, the hidden tab, the unmount ─

test('59 GL.9 (GL2 review D1): a poll read in flight when a click is refused 422 gateway-not-installed stops the poll when it answers (amended by 62 GE.1)', async () => {
  const poll = held()
  let p = 0
  const { bff } = await open({
    settings: ON,
    gatewayEnabled: () => {
      p += 1
      return p === 1 ? poll.answer() : reply(200, unit(true, 'active'))
    },
    gatewayPut: () => reply(422, { key: 'gateway-not-installed', args: [] }),
  })
  await step(5000)
  expect(pollsOf(bff), 'the poll is in flight').toBe(1)
  fireEvent.click(sw())
  await step(1000)
  expect(main().textContent, 'the gone view shows').toContain(
    en('settings-gateway-not-installed'),
  )
  poll.resolve(reply(200, unit(true, 'active')))
  await step(1000)
  const at = pollsOf(bff)
  await step(20_000)
  expect(pollsOf(bff), 'no read once the view is gone').toBe(at)
})

test('59 GL.2 (GL2 review G1): a poll read held while the tab hides, then shown again, is not doubled (amended by 62 GE.1)', async () => {
  const poll = held()
  let p = 0
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: () => {
      p += 1
      return p === 1 ? poll.answer() : reply(200, unit(false, 'inactive'))
    },
  })
  await step(5000)
  expect(pollsOf(bff), 'the first read is held').toBe(1)
  showTab('hidden')
  await step(1000)
  showTab('visible')
  await step(20_000)
  expect(pollsOf(bff), 'no second read while the first is held').toBe(1)
  poll.resolve(reply(200, unit(false, 'inactive')))
  await settle()
})

test('59 GL.2 (GL2 review G2): after an unmount, a return to visible sends no read (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(false, 'inactive')),
  })
  await step(2000)
  navigate('#/')
  await settle()
  showTab('visible')
  await step(10_000)
  expect(pollsOf(bff)).toBe(0)
})

test('59 GL.3 (designer review): a click whose 200 is already settled moves the next poll to 5 s after the action ends, not to the arrival timer (amended by 62 GE.1)', async () => {
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(unit(true, 'active')),
    gatewayPut: () => reply(200, unit(true, 'active')),
  })
  await step(2000)
  fireEvent.click(sw())
  await settle()
  expect(statusOf(), 'the action ended at once').toBe(
    en('settings-gateway-turned-on'),
  )
  await step(3000)
  expect(pollsOf(bff), 'no poll at 5 s').toBe(0)
  await step(2000)
  expect(pollsOf(bff), 'one poll at 7 s, 5 s after the end').toBe(1)
})
