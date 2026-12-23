// fe/src/SettingsGatewayStale63.test.tsx
// Brief 63 (fe/briefs/63-stale-state.md), slice SL1: the stale-state line on
// Settings > Gateway. "63 SL.n" is the brief's criterion n. The poll is
// GET /api/gateway/enabled (5 s cadence, brief 59); the clock is fake for the
// timers and for Date, so every moment is exact.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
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
const ON = body(true, 'active')

/** A poll answer: the unit, or a failure as a fetch answers it. */
type Answer = () => Promise<Response>

const FAIL: Record<string, Answer> = {
  reject: () => Promise.reject(new TypeError('Failed to fetch')),
  error: () => Promise.resolve(reply(500, { key: 'client-failed', args: [] })),
  unavailable: () =>
    Promise.resolve(reply(503, { key: 'client-unavailable', args: [] })),
  timeout: () =>
    Promise.resolve(reply(504, { key: 'client-timeout', args: [] })),
  malformed: () => Promise.resolve(reply(200, {})),
  refused: () =>
    Promise.resolve(reply(422, { key: 'gateway-some-other', args: [] })),
  unauthorized: () =>
    Promise.resolve(reply(401, { key: 'session-required', args: [] })),
}

const good =
  (u: Unit): Answer =>
  () =>
    Promise.resolve(reply(200, u))

/** GET /api/gateway/enabled answers `seq` in turn; the last one again after. */
function pollsSeq(...seq: Array<Unit | Answer>) {
  let i = 0
  return () => {
    const r = seq[Math.min(i, seq.length - 1)]!
    i += 1
    return typeof r === 'function' ? r() : Promise.resolve(reply(200, r))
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

/**
 * Renders the app, signs in, and moves to the Gateway page on the fake clock.
 * `at` sets the clock first, so the page's first draw (the last good answer
 * the line names) happens at that moment. Returns that moment as `drawn`.
 */
async function open(options: BffOptions = {}, at?: Date) {
  const bff = fakeBff({ settings: OFF, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  // The nav's read of the gateway is the session's first one (62 GE.1).
  await quiet(bff)
  exactClock()
  if (at !== undefined) vi.setSystemTime(at)
  navigate(HASH)
  for (let i = 0; i < 10; i++) await settle()
  return { bff, main: screen.getByRole('main'), drawn: new Date(Date.now()) }
}

const main = () => screen.getByRole('main')

/** The stale-state region: always present on the installed page (SL.1). */
const region = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('div.stale-state[role="status"]')

/** The line in the region, or null while it is empty (SL.2). */
const noticeOf = (): HTMLElement | null =>
  region()?.querySelector<HTMLElement>('p.notice') ?? null

const statusOf = (): string =>
  main().querySelector('#settings-gateway-status')?.textContent?.trim() ?? ''

const alertOf = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('#settings-gateway-alert')

const sw = (): HTMLInputElement =>
  screen.getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement

const stateOf = (): string =>
  main().querySelector('#settings-gateway-state')?.textContent?.trim() ?? ''

/** The time the line names, as the brief's section 1 decision 10 gives it. */
const shortTime = (d: Date) =>
  d.toLocaleTimeString(undefined, { timeStyle: 'medium' })
const dayTime = (d: Date) =>
  d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })

/** The line's sentence, with its time element, as the page shows it. */
const sentenceOf = (): string =>
  noticeOf()?.querySelector('span')?.textContent?.trim() ?? ''

const timeOf = (): HTMLTimeElement | null =>
  noticeOf()?.querySelector<HTMLTimeElement>('span time') ?? null

/** Moves the focus to `el`. */
function focusOn(el: HTMLElement) {
  act(() => {
    el.focus()
  })
}

const SAME_DAY = new Date(2026, 11, 10, 12, 0, 0)

// ── SL.1: the region ────────────────────────────────────────────────────

test('63 SL.1: the page holds one empty div.stale-state role=status right after the switch and before the hint', async () => {
  await open({ gatewayEnabled: pollsSeq(unit(false, 'inactive')) })
  const r = region()
  expect(r, 'the stale-state region').not.toBeNull()
  expect(r!.previousElementSibling?.className).toBe('gateway-switch')
  expect(r!.nextElementSibling?.id).toBe('settings-gateway-hint')
  expect(r!.textContent, 'empty while fresh').toBe('')
  expect(r!.children, 'no child while fresh (SL.7)').toHaveLength(0)
})

test('63 SL.1: good reads at 5, 10 and 15 s keep the region empty', async () => {
  await open({ gatewayEnabled: pollsSeq(unit(false, 'inactive')) })
  await step(15_000)
  expect(region()).not.toBeNull()
  expect(region()!.children).toHaveLength(0)
})

// ── SL.2: when the line shows ───────────────────────────────────────────

test('63 SL.2: a failed read shows the line only at 15 s after the last good answer, and the Switch and state keep their values', async () => {
  const { drawn } = await open({
    settings: ON,
    gatewayEnabled: pollsSeq(FAIL.reject!),
  })
  await step(10_000)
  expect(noticeOf(), 'no line at 10 s (failed at 5 and 10 s)').toBeNull()
  await step(5000)
  expect(noticeOf(), 'the line at 15 s').not.toBeNull()
  expect(sentenceOf()).toBe(en('stale-state', shortTime(drawn)))
  expect(sw().checked, 'the Switch keeps the last good value').toBe(true)
  expect(stateOf(), 'the state keeps the last good value').toBe(
    en('instance-state-active'),
  )
})

test.each([
  ['a network failure', 'reject'],
  ['a 500', 'error'],
  ['a 503 client-unavailable', 'unavailable'],
  ['a 504 client-timeout', 'timeout'],
  ['a 200 that is not the unit', 'malformed'],
  ['a 422 of another key', 'refused'],
] as const)(
  '63 SL.2 and SL.6: a failed poll read (%s) shows the line at 15 s',
  async (_label, failure) => {
    await open({
      settings: ON,
      gatewayEnabled: pollsSeq(FAIL[failure]!),
    })
    await step(14_500)
    expect(noticeOf(), 'not before 15 s').toBeNull()
    await step(500)
    expect(noticeOf(), 'at 15 s').not.toBeNull()
  },
)

// ── SL.3: said once, no focus ───────────────────────────────────────────

test('63 SL.3: while the reads keep failing the line is the same node with the same text', async () => {
  const { drawn } = await open({ gatewayEnabled: pollsSeq(FAIL.reject!) })
  await step(15_000)
  const first = noticeOf()
  expect(first, 'the line at 15 s').not.toBeNull()
  await step(5000)
  expect(noticeOf(), 'the same node at 20 s').toBe(first)
  await step(5000)
  expect(noticeOf(), 'the same node at 25 s').toBe(first)
  await step(35_000)
  expect(noticeOf(), 'the same node at 60 s').toBe(first)
  expect(sentenceOf()).toBe(en('stale-state', shortTime(drawn)))
})

test('63 SL.3: the line takes no focus, and the status line and the alert stay as they were', async () => {
  await open({ gatewayEnabled: pollsSeq(FAIL.reject!) })
  focusOn(sw())
  expect(statusOf()).toBe('')
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  expect(document.activeElement, 'the focus stays on the Switch').toBe(sw())
  expect(statusOf(), 'the status line unchanged').toBe('')
  expect(alertOf(), 'no alert').toBeNull()
})

// ── SL.4: the time ──────────────────────────────────────────────────────

test('63 SL.4: the time is the last good answer moment: dateTime its ISO string, the text the time with seconds on today (124 GS124.5)', async () => {
  const { drawn } = await open(
    { gatewayEnabled: pollsSeq(FAIL.reject!) },
    SAME_DAY,
  )
  await step(15_000)
  const time = timeOf()
  expect(time, 'a time element in the line').not.toBeNull()
  expect(time!.getAttribute('dateTime')).toBe(drawn.toISOString())
  expect(time!.textContent).toBe(shortTime(drawn))
})

test('63 SL.4: a last good answer from yesterday shows the date and the time, not the short time alone', async () => {
  // The draw at 23:59:50 on 10 Dec; the failure at 15 s ends at 00:00:05 on 11 Dec.
  const { drawn } = await open(
    { gatewayEnabled: pollsSeq(FAIL.reject!) },
    new Date(2026, 11, 10, 23, 59, 50),
  )
  await step(15_000)
  const time = timeOf()
  expect(time, 'a time element in the line').not.toBeNull()
  expect(time!.getAttribute('dateTime')).toBe(drawn.toISOString())
  expect(time!.textContent).toBe(dayTime(drawn))
})

// ── SL.5: it clears ─────────────────────────────────────────────────────

test('63 SL.5: the next good answer empties the region; a later stale period shows the line with the new moment', async () => {
  const { drawn } = await open(
    {
      gatewayEnabled: pollsSeq(
        FAIL.reject!,
        FAIL.reject!,
        FAIL.reject!,
        good(unit(false, 'inactive')),
        FAIL.reject!,
      ),
    },
    SAME_DAY,
  )
  await step(15_000)
  expect(noticeOf(), 'the first line at 15 s').not.toBeNull()
  await step(5000)
  expect(region()!.children, 'cleared by the good answer at 20 s').toHaveLength(
    0,
  )
  await step(10_000)
  expect(noticeOf(), 'still empty at 30 s (10 s after the answer)').toBeNull()
  await step(5000)
  const at20 = new Date(drawn.getTime() + 20_000)
  expect(noticeOf(), 'the line again at 35 s').not.toBeNull()
  expect(timeOf()!.getAttribute('dateTime')).toBe(at20.toISOString())
})

// ── SL.6: what counts on the Gateway page ───────────────────────────────

test("63 SL.6: the Switch's PUT 200 is a good answer: it empties the line", async () => {
  let settings = 0
  await open({
    settings: () => {
      settings += 1
      return settings === 1 ? reply(200, OFF) : reply(200, ON)
    },
    gatewayEnabled: pollsSeq(FAIL.reject!),
    gatewayPut: () => reply(200, unit(true, 'active')),
  })
  await step(15_000)
  expect(noticeOf(), 'the line before the click').not.toBeNull()
  fireEvent.click(sw())
  await settle()
  expect(region()!.children, 'the PUT 200 cleared the line').toHaveLength(0)
})

test('63 SL.6: a 401 signs out and the line goes with the page', async () => {
  await open({
    settings: ON,
    gatewayEnabled: pollsSeq(
      FAIL.reject!,
      FAIL.reject!,
      FAIL.reject!,
      FAIL.unauthorized!,
    ),
  })
  await step(15_000)
  expect(noticeOf(), 'the line before the sign-out').not.toBeNull()
  await step(5000)
  expect(main().querySelector('h1')?.textContent).toBe(en('signin-title'))
  expect(
    main().querySelector('div.stale-state'),
    'no region on sign-in',
  ).toBeNull()
})

test('63 SL.6: a poll of installed false takes the line with the page', async () => {
  await open({
    settings: ON,
    gatewayEnabled: pollsSeq(FAIL.reject!, FAIL.reject!, FAIL.reject!, {
      installed: false,
      enabled: false,
      state: 'inactive',
    }),
  })
  await step(15_000)
  expect(noticeOf(), 'the line before the view changes').not.toBeNull()
  await step(5000)
  expect(main().textContent).toContain(en('settings-gateway-not-installed'))
  expect(
    main().querySelector('div.stale-state'),
    'no region in the gone view',
  ).toBeNull()
})

// ── SL.6: the reads that feed the rule, beyond the poll ─────────────────

const POLL = '/api/gateway/enabled'
const KEY_LIST = {
  keys: [
    {
      id: '3f2a9c01',
      name: 'laptop',
      created: 1765378800,
      createdBy: 'emiliano',
    },
  ],
}
const NEW_KEY = { id: '5c0ffee1', key: `pai_5c0ffee1_${'ab'.repeat(32)}` }

/** Polls sent so far: every GET of the gateway but the nav's first one. */
const pollReads = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('GET', POLL).length - 1

// 1. The Switch's read-back (readUnit) feeds the rule.
test.each([
  ['a network failure', 'reject'],
  ['a 500', 'error'],
  ['a 200 that is not the unit', 'malformed'],
] as const)(
  '63 SL.6: a failed read-back (%s) shows the line at 15 s after the last good answer, and the next good read-back clears it',
  async (_label, failure) => {
    let reads = 0
    const { drawn } = await open({
      settings: () => {
        reads += 1
        // Read 1 is the arrival draw; reads 2 to 17 fail; 18 on answer active.
        if (reads === 1) return reply(200, OFF)
        if (reads <= 17) return FAIL[failure]!()
        return reply(200, ON)
      },
      gatewayPut: () => reply(200, unit(true, 'activating')),
    })
    // The clock moves between the draw and the click, so the line's time tells
    // which of the two answers the age counts from.
    await step(2_000)
    fireEvent.click(sw())
    const clicked = new Date(Date.now())
    expect(clicked.getTime()).toBeGreaterThan(drawn.getTime())
    await settle()
    // The PUT's 200 is the last good answer: the read-backs age from it.
    await step(14_250)
    expect(noticeOf(), 'no line at 14.25 s (15 failed read-backs)').toBeNull()
    expect(reads, 'the draw and 15 read-backs').toBe(16)
    await step(950)
    expect(noticeOf(), 'the line at 15.2 s (the 16th read-back)').not.toBeNull()
    expect(reads, 'the draw and 16 read-backs').toBe(17)
    expect(timeOf()!.getAttribute('dateTime')).toBe(clicked.toISOString())
    await step(950)
    expect(noticeOf(), 'the good read-back clears the line').toBeNull()
    expect(region()!.children).toHaveLength(0)
  },
)

// 2. A poll overtaken by a click does not count as a failure.
test('63 SL.6: a poll a click overtook does not count as a failure: its late rejection, at 16 s, shows no line', async () => {
  let rejectPoll: (e: unknown) => void = () => undefined
  const { bff } = await open({
    settings: OFF,
    gatewayEnabled: () =>
      new Promise<Response>((_resolve, reject) => {
        rejectPoll = reject
      }),
    // The Switch's write stays in flight: only the poll's late answer is tested.
    gatewayPut: () => new Promise<Response>(() => undefined),
  })
  await step(5000)
  expect(pollReads(bff), 'the poll at 5 s is in flight').toBe(1)
  await step(10_000)
  expect(noticeOf(), 'no line at 15 s, the poll unanswered').toBeNull()
  fireEvent.click(sw())
  await settle()
  await step(1000)
  rejectPoll(new TypeError('Failed to fetch'))
  await settle()
  expect(noticeOf(), 'the overtaken poll is no failed read').toBeNull()
  expect(region()!.children).toHaveLength(0)
})

// 3. The keys card's hold: nothing is read while the panel shows; the read at
// Done (68 NK.4, unconditional) fails and, 15 s or more after the last good
// answer, shows the line at once; the 5 s cadence then continues.
test("63 SL.6: while the keys card's panel holds the poll nothing is read; the failed read at Done shows the line at once, then the 5 s cadence continues (amended by 68 NK.4)", async () => {
  const { bff, main, drawn } = await open({
    gatewayKeys: () => reply(200, KEY_LIST),
    gatewayKeyCreate: () => reply(201, NEW_KEY),
    gatewayEnabled: () => Promise.reject(new TypeError('Failed to fetch')),
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  const form = main.querySelector<HTMLElement>('form')!
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('gateway-key-name') }),
    { target: { value: 'tablet' } },
  )
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await settle()
  expect(
    main.querySelector('#gateway-key-made'),
    'the panel shows',
  ).not.toBeNull()
  await step(20_000)
  expect(pollReads(bff), 'no poll read while the panel holds').toBe(0)
  expect(noticeOf(), 'nothing failed, so no line').toBeNull()
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-key-done') }),
  )
  await settle()
  expect(pollReads(bff), 'one read at once at Done (68 NK.4)').toBe(1)
  expect(
    noticeOf(),
    'the failed read at Done shows the line at once',
  ).not.toBeNull()
  await step(4999)
  expect(pollReads(bff), 'not yet at 4 999 ms after Done').toBe(1)
  await step(1)
  expect(pollReads(bff), 'the poll at 5 000 ms after Done').toBe(2)
  expect(timeOf()!.getAttribute('dateTime')).toBe(drawn.toISOString())
})

// 4. A PUT 200 whose body is not a unit: refused, and the line stays.
test('63 SL.6: a PUT 200 whose body is not a unit does not clear the line: the page refuses it and the line stays', async () => {
  await open({
    settings: OFF,
    gatewayEnabled: pollsSeq(FAIL.reject!),
    gatewayPut: () => reply(200, {}),
  })
  await step(15_000)
  expect(noticeOf(), 'the line before the click').not.toBeNull()
  const before = sentenceOf()
  fireEvent.click(sw())
  await settle()
  expect(alertOf()?.textContent, 'the page refuses the answer').toContain(
    en('request-failed'),
  )
  expect(noticeOf(), 'the refusal leaves the line').not.toBeNull()
  expect(sentenceOf()).toBe(before)
})
