// fe/src/SettingsGatewayHide80.test.tsx
// Brief 80 (fe/briefs/80-polish-leftovers.md), criterion 80.1: when the
// poll's change sentence and a unit note are both present, the status
// sentence takes `.visually-hidden` and the note is the line the eye reads;
// with only the status sentence, it renders as today. The poll is
// GET /api/gateway/enabled (5 s cadence, brief 59); the clock is fake for
// the timers and for Date, so every moment is exact. The harness is
// SettingsGatewayLive59.test.tsx's, repeated here because a test file
// imports no other test file.
import { act, cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'

const HASH = '#/settings/gateway'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Unit = { installed: boolean; enabled: boolean; state: string }

const unit = (enabled: boolean, state: string): Unit => ({
  installed: true,
  enabled,
  state,
})

const body = (enabled: boolean, state: string): SettingsBody => ({
  ...SETTINGS,
  gateway: { installed: true, enabled, state },
})

const OFF = body(false, 'inactive')

/** GET /api/gateway/enabled answers `seq` in turn; the last one again after.
 * The nav's read (62 GE.1) is answered from the settings, so the sequence
 * answers the polls only. */
function pollsSeq(...seq: Unit[]) {
  let i = 0
  return () => {
    const r = seq[Math.min(i, seq.length - 1)]!
    i += 1
    return Promise.resolve(reply(200, r))
  }
}

/** The fake clock: the timers the page uses and Date; fetch's streams stay real. */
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

/** Renders the app, signs in, and moves to the Gateway page on the fake clock. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: OFF, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // 62 GE.1: the session's one read is the nav's, sent before any page's poll.
  await quiet(bff)
  exactClock()
  navigate(HASH)
  for (let i = 0; i < 10; i++) await settle()
  return { bff, main: screen.getByRole('main') }
}

const main = () => screen.getByRole('main')

const statusLine = (): HTMLElement =>
  main().querySelector('#settings-gateway-status') as HTMLElement

const noteLine = (): HTMLElement | null =>
  main().querySelector('#settings-gateway-note')

// ── 80.1: the two lines' joint showing ───────────────────────────────────

test("80.1: when the poll's change sentence and a note are both set, the status sentence is visually hidden and the note is the line the eye reads", async () => {
  // The page arrives Off and the poll sees the gateway active while the
  // switch is off: the settled pair is new to the page (the change sentence)
  // and the unit is a start outside the page (the note).
  await open({ gatewayEnabled: pollsSeq(unit(false, 'active')) })
  await step(5000)
  const status = statusLine()
  expect(status.textContent?.trim(), 'the sentence still says the change').toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-off'),
      en('instance-state-active'),
    ),
  )
  expect(
    status.classList.contains('visually-hidden'),
    'the sentence leaves the visual flow, still in the accessibility tree',
  ).toBe(true)
  const note = noteLine()
  expect(note, 'the note shows').not.toBeNull()
  expect(note!.textContent?.trim()).toBe(en('settings-gateway-started-by-hand'))
  expect(
    note!.classList.contains('visually-hidden'),
    'the note is the visible line',
  ).toBe(false)
})

test('80.1: with only the status sentence and no note, the status is not hidden', async () => {
  // The poll sees the gateway on: the settled pair is new to the page (the
  // change sentence), and an on unit carries no note.
  await open({ gatewayEnabled: pollsSeq(unit(true, 'active')) })
  await step(5000)
  const status = statusLine()
  expect(status.textContent?.trim(), 'the sentence says the change').toBe(
    en(
      'settings-gateway-changed',
      en('instances-boot-on'),
      en('instance-state-active'),
    ),
  )
  expect(
    status.classList.contains('visually-hidden'),
    'the status alone renders as today',
  ).toBe(false)
  expect(noteLine(), 'no note beside it').toBeNull()
})
