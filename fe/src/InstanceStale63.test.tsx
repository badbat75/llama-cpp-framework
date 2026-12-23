// fe/src/InstanceStale63.test.tsx
// Brief 63 (fe/briefs/63-stale-state.md), slice SL2: the stale-state line on
// the instance page. "63 SL.n" is the brief's criterion n. The poll is
// GET /api/instances (5 s idle, brief 41); the clock is fake for the timers and
// for Date, so every moment is exact. Failed reads answer `{error}` through the
// shared store, so a poll's failure is any answer the page does not draw from.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

const HASH = '#/instances/default'

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Answer = () => Promise<Response>

/** The list with the default instance in `state` (the page's id is `default`). */
const list = (state: string): Instance[] => [
  { id: 'default', label: 'default', engine: 'llama.cpp', state },
  { id: 'coder', label: 'coder', engine: 'llama.cpp', state: 'inactive' },
]

const LIST_WITHOUT_DEFAULT: Instance[] = [
  { id: 'coder', label: 'coder', engine: 'llama.cpp', state: 'inactive' },
]

const good = (): Answer => () => Promise.resolve(reply(200, list('inactive')))

const FAIL: Record<string, Answer> = {
  reject: () => Promise.reject(new TypeError('Failed to fetch')),
  error: () => Promise.resolve(reply(500, { key: 'client-failed', args: [] })),
  unauthorized: () =>
    Promise.resolve(reply(401, { key: 'session-required', args: [] })),
  withoutId: () => Promise.resolve(reply(200, LIST_WITHOUT_DEFAULT)),
}

/** GET /api/instances answers `seq` in turn; the last one again after. */
function seq(...answers: Answer[]): Answer {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    return a()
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

/** Lets the pending answers and renders land, at the current fake instant. */
async function flush() {
  await act(async () => {
    for (let i = 0; i < 4; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

/** Advances the fake clock by `ms` in 500 ms slices, settling each one. */
async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    const d = Math.min(500, left)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(d)
    })
    await new Promise((resolve) => setImmediate(resolve))
  }
  await flush()
}

/**
 * Renders the app on the instance page on the fake clock. `at` sets the clock
 * before the page's first draw, so the last good answer is that moment; the
 * returned `drawn` is that moment.
 */
async function open(options: BffOptions = {}, at?: Date) {
  exactClock()
  if (at !== undefined) vi.setSystemTime(at)
  startAt(HASH)
  const bff = fakeBff({ ...options })
  render(<App />)
  await flush()
  const main = screen.getByRole('main')
  return { bff, main, drawn: new Date(Date.now()) }
}

const main = () => screen.getByRole('main')

/** The stale-state region: always present on the instance page (SL.8). */
const region = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('div.stale-state[role="status"]')

/** The line in the region, or null while it is empty (SL.2). */
const noticeOf = (): HTMLElement | null =>
  region()?.querySelector<HTMLElement>('p.notice') ?? null

/** The line's sentence, as the page shows it. */
const sentenceOf = (): string =>
  noticeOf()?.querySelector('span')?.textContent?.trim() ?? ''

const timeOf = (): HTMLTimeElement | null =>
  noticeOf()?.querySelector<HTMLTimeElement>('span time') ?? null

/** The time the line names, as brief 63 decision 10 gives it. */
const shortTime = (d: Date) =>
  d.toLocaleTimeString(undefined, { timeStyle: 'medium' })
const dayTime = (d: Date) =>
  d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })

const stateText = (key: string): string => en('instance-state', en(key))

const SAME_DAY = new Date(2026, 11, 10, 12, 0, 0)

/** Presses the page's Start button (the instance is inactive). */
function pressStart() {
  fireEvent.click(within(main()).getByRole('button', { name: en('run-start') }))
}

// ── SL.8: place and reads ───────────────────────────────────────────────

test('63 SL.8: the page holds one empty div.stale-state role=status right after the state paragraph, before the run buttons', async () => {
  const { main } = await open({ instances: list('inactive') })
  const r = region()
  expect(r, 'the stale-state region on the instance page').not.toBeNull()
  expect(r!.parentElement?.className, 'inside the header').toBe(
    'instance-header',
  )
  // 120 FU120.6: the state paragraph and the Show log link share a row.
  const row = r!.previousElementSibling
  expect(
    row?.classList.contains('instance-state-row'),
    'after the state row',
  ).toBe(true)
  expect(
    row?.querySelector('p.instance-state')?.textContent?.trim(),
    'right after the state row',
  ).toBe(stateText('instance-state-inactive'))
  expect(r!.children, 'no child while fresh (SL.7)').toHaveLength(0)
  const start = within(main).getByRole('button', { name: en('run-start') })
  expect(
    r!.compareDocumentPosition(start) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before the run buttons',
  ).toBeTruthy()
})

test('63 SL.8: good reads at 5, 10 and 15 s keep the region empty', async () => {
  await open({ instances: list('inactive') })
  await step(15_000)
  expect(region(), 'the region is still there').not.toBeNull()
  expect(region()!.children, 'empty after good reads').toHaveLength(0)
})

test.each([
  ['a rejection', 'reject'],
  ['a 500', 'error'],
  ['a 401 (the page keeps polling, S1b.2)', 'unauthorized'],
  ['a 200 list without the id', 'withoutId'],
] as const)(
  '63 SL.8: a failed read (%s) shows the line at 15 s after the last good answer, not at 14.5 s',
  async (_label, failure) => {
    const { drawn } = await open({ instances: seq(good(), FAIL[failure]!) })
    expect(region(), 'the region').not.toBeNull()
    await step(14_500)
    expect(noticeOf(), 'no line at 14.5 s').toBeNull()
    await step(500)
    expect(noticeOf(), 'the line at 15 s').not.toBeNull()
    expect(sentenceOf()).toBe(en('stale-state', shortTime(drawn)))
  },
)

test('63 SL.8: a 401 on the poll shows the line and signs nobody out: the page and its run buttons stay', async () => {
  await open({ instances: seq(good(), FAIL.unauthorized!) })
  await step(15_000)
  expect(noticeOf(), 'the line').not.toBeNull()
  expect(
    within(main()).queryByRole('heading', {
      level: 1,
      name: en('signin-title'),
    }),
    'no sign-in page',
  ).toBeNull()
  expect(
    within(main()).getByRole('button', { name: en('run-start') }),
    'the run buttons stay',
  ).toBeTruthy()
})

test('63 SL.8: a good read clears the line silently; a later stale period shows it with the new moment', async () => {
  const { drawn } = await open(
    {
      instances: seq(
        good(),
        FAIL.reject!,
        FAIL.reject!,
        FAIL.reject!,
        good(),
        FAIL.reject!,
      ),
    },
    SAME_DAY,
  )
  await step(15_000)
  expect(noticeOf(), 'the first line at 15 s').not.toBeNull()
  await step(5000)
  expect(region()!.children, 'cleared by the good read at 20 s').toHaveLength(0)
  await step(10_000)
  expect(noticeOf(), 'still empty at 30 s (10 s after the read)').toBeNull()
  await step(5000)
  const at20 = new Date(drawn.getTime() + 20_000)
  expect(noticeOf(), 'the line again at 35 s').not.toBeNull()
  expect(timeOf()!.getAttribute('dateTime')).toBe(at20.toISOString())
})

// ── SL.3: said once, no focus ───────────────────────────────────────────

test('63 SL.3: while the reads keep failing the line is the same node with the same text, and it is a status, not an alert', async () => {
  const { drawn } = await open({ instances: seq(good(), FAIL.reject!) })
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
  expect(within(main()).queryByRole('alert'), 'the line is no alert').toBeNull()
})

test('63 SL.3: the line takes no focus, and the run status keeps its text', async () => {
  await open({ instances: seq(good(), FAIL.reject!) })
  const start = within(main()).getByRole('button', { name: en('run-start') })
  act(() => start.focus())
  const status = main().querySelector('p.run-status')
  const before = status?.textContent
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  expect(document.activeElement, 'the focus stays on Start').toBe(start)
  expect(
    main().querySelector('p.run-status')?.textContent,
    'the status line unchanged',
  ).toBe(before)
})

// ── SL.4: the time ──────────────────────────────────────────────────────

test('63 SL.4: the time is the last good answer moment: dateTime its ISO string, the text the time with seconds on today (124 GS124.5)', async () => {
  const { drawn } = await open(
    { instances: seq(good(), FAIL.reject!) },
    SAME_DAY,
  )
  await step(15_000)
  const time = timeOf()
  expect(time, 'a time element in the line').not.toBeNull()
  expect(time!.getAttribute('dateTime')).toBe(drawn.toISOString())
  expect(time!.textContent).toBe(shortTime(drawn))
})

test('63 SL.4: a last good answer from yesterday shows the date and the time', async () => {
  // The draw at 23:59:50 on 10 Dec; the line at 15 s ends at 00:00:05 on 11 Dec.
  const { drawn } = await open(
    { instances: seq(good(), FAIL.reject!) },
    new Date(2026, 11, 10, 23, 59, 50),
  )
  await step(15_000)
  const time = timeOf()
  expect(time, 'a time element in the line').not.toBeNull()
  expect(time!.getAttribute('dateTime')).toBe(drawn.toISOString())
  expect(time!.textContent).toBe(dayTime(drawn))
})

// ── SL.9: beside the run status and the run alert ───────────────────────

test('63 SL.9: the line stands beside the run alert, which keeps its text', async () => {
  const { main } = await open({
    instances: seq(good(), FAIL.reject!),
    run: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  // The clock moves between the draw and the click (the 2xx-or-refusal of the
  // click is not a read, so it must not move the last good answer).
  await step(3000)
  pressStart()
  await flush()
  const alert = within(main).getByRole('alert')
  const alertText = alert.textContent
  expect(alertText, 'the run alert shows').toBeTruthy()
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  expect(
    within(main).getByRole('alert').textContent,
    'the run alert keeps its text',
  ).toBe(alertText)
  expect(region()!.contains(alert), 'the alert is not inside the line').toBe(
    false,
  )
})

test('63 SL.9: a run click 2xx is not a good answer: the line shows 15 s after the last read that answered, not after the click', async () => {
  const { drawn } = await open({
    instances: seq(good(), good(), FAIL.reject!),
  })
  // The poll at 5 s is the last good answer; the click comes at 9 s.
  await step(5000)
  const lastGood = new Date(drawn.getTime() + 5000)
  await step(4000)
  pressStart()
  await flush()
  await step(10_500)
  expect(
    noticeOf(),
    'no line at 19.5 s: the click did not reset, and the 15 s runs from 5 s',
  ).toBeNull()
  await step(500)
  expect(noticeOf(), 'the line at 20 s').not.toBeNull()
  expect(timeOf()!.getAttribute('dateTime')).toBe(lastGood.toISOString())
})

test('63 SL.9: the run timeout text and the line both show', async () => {
  await open({ instances: seq(good(), FAIL.reject!) })
  await step(1000)
  pressStart()
  await flush()
  await step(15_000)
  expect(noticeOf(), 'the line at 16 s').not.toBeNull()
  await step(45_000)
  const status = main().querySelector('p.run-status')
  expect(status?.textContent, 'the run timeout text').toBe(en('run-timeout'))
  expect(noticeOf(), 'the line still shows beside it').not.toBeNull()
})

// ── SL.8: the moment is the last good answer, whichever read gave it ────

test('63 SL.8: the first read answer sets the moment: answered at 3 s, the line at 15 s after that answer names it, not the mount (SL2 review)', async () => {
  const first = deferred()
  const { drawn } = await open({
    instances: seq(() => first.promise, FAIL.reject!),
  })
  await step(3000)
  const answered = new Date(drawn.getTime() + 3000)
  first.resolve(reply(200, list('inactive')))
  await flush()
  await step(14_500)
  expect(noticeOf(), 'no line 14.5 s after the answer').toBeNull()
  await step(500)
  expect(noticeOf(), 'the line 15 s after the answer').not.toBeNull()
  expect(timeOf()!.getAttribute('dateTime')).toBe(answered.toISOString())
  expect(sentenceOf()).toBe(en('stale-state', shortTime(answered)))
})

test('63 SL.8: the action poll read sets the moment: a click, a good action read at 2 s, then failures; the line at 17 s names that read (SL2 review)', async () => {
  const { drawn } = await open({
    instances: seq(good(), good(), FAIL.reject!),
  })
  await step(1000)
  pressStart()
  await flush()
  // The action read at 2 s answers good with the action still running (run
  // not null): start is not settled while the list says inactive.
  await step(1000)
  const read = new Date(drawn.getTime() + 2000)
  await step(14_000)
  expect(noticeOf(), 'no line 14 s after the action read').toBeNull()
  await step(1000)
  expect(noticeOf(), 'the line 15 s after the action read').not.toBeNull()
  expect(timeOf()!.getAttribute('dateTime')).toBe(read.toISOString())
})

// ── SL.8: a first read that fails (no good answer yet) ──────────────────

test('63 SL.8: a first read that fails at once shows no line, and no poll follows: one read in 60 s (guard of today: next stays null; SL2 review)', async () => {
  let reads = 0
  await open({
    instances: () => {
      reads += 1
      return FAIL.reject!()
    },
  })
  await step(60_000)
  expect(region(), 'no region before a good read').toBeNull()
  expect(noticeOf(), 'no line ever').toBeNull()
  expect(reads, 'no poll after a failed first read').toBe(1)
})

test('63 SL.8: a first read that hangs 20 s and then fails shows no region and no line, and no poll follows (guard of today: the region sits in the instance header, drawn after a good read; SL2 review)', async () => {
  const first = deferred()
  let reads = 0
  await open({
    instances: () => {
      reads += 1
      return reads === 1 ? first.promise : FAIL.error!()
    },
  })
  await step(20_000)
  first.resolve(reply(500, { key: 'client-failed', args: [] }))
  await flush()
  await step(60_000)
  expect(
    region(),
    'no region: no instance header before a good read',
  ).toBeNull()
  expect(noticeOf(), 'no line ever').toBeNull()
  expect(reads, 'no poll after a failed first read').toBe(1)
})
