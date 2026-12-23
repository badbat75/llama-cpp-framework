// fe/src/HfWaitStale63.test.tsx
// Brief 63 (fe/briefs/63-stale-state.md), slice SL3, the Hugging Face Waiting
// panel on the node page: the stale-state line (SL.11). "63 SL.n" is the brief's
// criterion n. The poll is GET /api/hf/account every 5 s while a device code
// waits (E2.7, HfAccount.tsx POLL_MS); the clock is fake for the timers and for
// Date, so every moment is exact.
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
  DEVICES,
  en,
  fakeBff,
  HF_ACCOUNT,
  HF_FLOW,
  NODE,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

type Answer = () => Promise<Response>

const SAME_DAY = new Date(2026, 11, 10, 12, 0, 0)

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Answers ─────────────────────────────────────────────────────────────

/** A GET /api/hf/account answer: the account with `over` on the unconfigured default. */
function account(over: Record<string, unknown> = {}): Answer {
  return () =>
    Promise.resolve(
      reply(200, {
        ...HF_ACCOUNT,
        configured: true,
        account: null,
        state: 'none',
        flow: null,
        ...over,
      }),
    )
}

/** The account with no flow: the Connect button shows. */
const IDLE = account()
/** The account while this session's code waits: a good poll. */
const WAITING = account({ flow: HF_FLOW })

/** The failed reads: a rejection, or a status other than 2xx, 401 and 403. */
const FAIL: Record<string, Answer> = {
  reject: () => Promise.reject(new TypeError('Failed to fetch')),
  error: () => Promise.resolve(reply(500, { key: 'client-failed', args: [] })),
  unavailable: () =>
    Promise.resolve(reply(503, { key: 'client-unavailable', args: [] })),
  unreadable: () => Promise.resolve(reply(200, {})),
}

/** The poll's 401: the session is gone (the page leaves). */
const UNAUTHORIZED: Answer = () =>
  Promise.resolve(reply(401, { key: 'session-required', args: [] }))

/** The manager's 403 for a signed-in user outside the group: the page leaves. */
const FORBIDDEN: Answer = () =>
  Promise.resolve(reply(403, { key: 'session-not-administrator', args: [] }))

/** The answers in turn; the last one again after. */
function seq(...answers: Answer[]): Answer {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    return a()
  }
}

// ── Clock and helpers ───────────────────────────────────────────────────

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
  await new Promise((resolve) => setImmediate(resolve))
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

const main = () => screen.getByRole('main')

/** The account section, by its name. */
const section = (): HTMLElement =>
  within(main()).getByRole('region', { name: en('hf-title') })

/** The Connect button, when it shows. */
const connectButton = (): HTMLElement | null =>
  screen.queryByRole('button', { name: en('hf-connect') })

/** The Waiting panel, once it shows. */
const panelOf = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('.hf-wait')

/** The Hugging Face section: the Usage section (70 MT.3) holds a stale-state line of its own. */
const hfSection = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('section.hf-account')

/** The stale-state region of the panel: always present while it shows (SL.11). */
const region = (): HTMLElement | null =>
  panelOf()?.querySelector<HTMLElement>('div.stale-state[role="status"]') ??
  null

/** The line in the region, or null while it is empty. */
const noticeOf = (): HTMLElement | null =>
  region()?.querySelector<HTMLElement>('p.notice') ?? null

/** The line's sentence, as the page shows it. */
const sentenceOf = (): string =>
  noticeOf()?.querySelector('span')?.textContent?.trim() ?? ''

const timeOf = (): HTMLTimeElement | null =>
  noticeOf()?.querySelector<HTMLTimeElement>('span time') ?? null

/** The moment as brief 63 decision 10 shows it: the time alone on today's date. */
function shownOf(d: Date): string {
  return d.toDateString() === new Date().toDateString()
    ? d.toLocaleTimeString(undefined, { timeStyle: 'medium' })
    : d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

/**
 * The node page on the fake clock, its account read answered by `hfAccount`.
 * The clock is set before the page's first draw, so the mount read is the
 * account's last good answer at `SAME_DAY`.
 */
async function open(hfAccount: Answer, extra: BffOptions = {}) {
  const bff = fakeBff({ node: NODE, devices: DEVICES, hfAccount, ...extra })
  exactClock()
  vi.setSystemTime(SAME_DAY)
  startAt('#/node')
  render(<App />)
  for (let i = 0; i < 50 && connectButton() === null; i++) await flush()
  return { bff, drawn: new Date(Date.now()) }
}

/**
 * Presses Connect. The 202 that opens the panel is the good answer; the moment
 * before the press is that answer's moment.
 */
async function connect(): Promise<Date> {
  const at = new Date(Date.now())
  fireEvent.click(
    within(section()).getByRole('button', { name: en('hf-connect') }),
  )
  await flush()
  return at
}

// ── SL.11: place ────────────────────────────────────────────────────────

test('63 SL.11: the region sits in .hf-wait right after the hf-wait-note and before Cancel', async () => {
  await open(IDLE)
  await connect()
  const box = panelOf()
  expect(box, 'the Waiting panel').not.toBeNull()
  const r = region()
  expect(r, 'the stale-state region').not.toBeNull()
  expect(r!.parentElement, 'a child of the panel').toBe(box)
  expect(r!.previousElementSibling?.tagName, 'after a paragraph').toBe('P')
  expect(
    r!.previousElementSibling?.textContent,
    'right after the hf-wait-note',
  ).toBe(en('hf-wait-note'))
  const cancel = within(box!).getByRole('button', { name: en('hf-cancel') })
  expect(
    r!.compareDocumentPosition(cancel) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before Cancel',
  ).toBeTruthy()
  expect(r!.children, 'empty while fresh').toHaveLength(0)
})

// ── SL.11: good and failed reads ────────────────────────────────────────

test('63 SL.11: good reads at 5, 10 and 15 s keep the region empty', async () => {
  await open(seq(IDLE, WAITING))
  await connect()
  await step(15_000)
  expect(panelOf(), 'the panel still waits').not.toBeNull()
  expect(region(), 'the region is still there').not.toBeNull()
  expect(region()!.children, 'empty after good reads').toHaveLength(0)
})

test("63 SL.11: failed reads at 5 and 10 s show nothing; the one at 15 s shows the line with the Connect answer's moment", async () => {
  await open(seq(IDLE, FAIL.reject!))
  await step(3000)
  const connected = await connect()
  await step(10_000)
  expect(noticeOf(), 'no line at 10 s').toBeNull()
  await step(5000)
  expect(noticeOf(), 'the line at 15 s').not.toBeNull()
  expect(sentenceOf()).toBe(en('stale-state', shownOf(connected)))
  expect(timeOf()!.getAttribute('dateTime')).toBe(connected.toISOString())
})

test.each([
  ['a rejection', 'reject'],
  ['a 500', 'error'],
  ['a 503', 'unavailable'],
  ['a 200 the page cannot read', 'unreadable'],
] as const)(
  '63 SL.11: a failed read (%s) shows the line at 15 s, not at 10 s',
  async (_label, failure) => {
    await open(seq(IDLE, FAIL[failure]!))
    await connect()
    await step(10_000)
    expect(noticeOf(), 'no line at 10 s').toBeNull()
    await step(5000)
    expect(noticeOf(), 'the line at 15 s').not.toBeNull()
  },
)

test.each<[string, Answer]>([
  ['a 401', UNAUTHORIZED],
  ['a 403 from the manager', FORBIDDEN],
])(
  '63 SL.11: at 15 s, %s signs out: the panel and its line leave with the page',
  async (_label, sign) => {
    await open(seq(IDLE, FAIL.reject!, FAIL.reject!, sign))
    await connect()
    await step(15_000)
    expect(panelOf(), 'the panel is gone').toBeNull()
    expect(
      document.querySelector('.stale-state'),
      'no line anywhere',
    ).toBeNull()
  },
)

// ── SL.11: the panel closes ─────────────────────────────────────────────

test('63 SL.11: Cancel closes the panel and takes the line with it', async () => {
  await open(seq(IDLE, FAIL.reject!, FAIL.reject!, FAIL.reject!, IDLE))
  await connect()
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  fireEvent.click(
    within(panelOf()!).getByRole('button', { name: en('hf-cancel') }),
  )
  await flush()
  expect(panelOf(), 'the panel closed').toBeNull()
  expect(hfSection()?.querySelector('.stale-state'), 'the line went').toBeNull()
})

test.each<[string, Record<string, unknown>]>([
  ['approved', { state: 'ok', account: 'alice' }],
  ['ended', { state: 'expired' }],
])(
  '63 SL.11: when the code is %s the panel closes and the line goes with it',
  async (_label, over) => {
    await open(
      seq(IDLE, FAIL.reject!, FAIL.reject!, FAIL.reject!, account(over)),
    )
    await connect()
    await step(15_000)
    expect(noticeOf(), 'the line shows').not.toBeNull()
    await step(5000)
    expect(panelOf(), 'the panel closed').toBeNull()
    expect(
      hfSection()?.querySelector('.stale-state'),
      'the region went with it',
    ).toBeNull()
  },
)

test('63 SL.11: a new Connect after a closed panel opens it with no line', async () => {
  await open(seq(IDLE, FAIL.reject!, FAIL.reject!, FAIL.reject!, IDLE))
  await connect()
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  fireEvent.click(
    within(panelOf()!).getByRole('button', { name: en('hf-cancel') }),
  )
  await flush()
  expect(panelOf(), 'the panel closed').toBeNull()
  await connect()
  expect(panelOf(), 'a new panel').not.toBeNull()
  expect(region(), 'its region').not.toBeNull()
  expect(region()!.children, 'no line for the new panel').toHaveLength(0)
})

// ── SL.11: the guards of a read the page no longer shows ────────────────

/** A read the test answers by hand: it resolves or rejects when told to. */
function gate(): {
  answer: Answer
  resolve: (r: Response) => void
  reject: (e: unknown) => void
} {
  let resolve!: (r: Response) => void
  let reject!: (e: unknown) => void
  return {
    answer: () =>
      new Promise<Response>((res, rej) => {
        resolve = res
        reject = rej
      }),
    resolve: (r) => resolve(r),
    reject: (e) => reject(e),
  }
}

test('63 SL.11: a read overtaken by a Cancel that then fails shows no line when it fails 15 s after the last good answer', async () => {
  const poll = gate()
  const { bff } = await open(seq(IDLE, poll.answer), {
    hfCancel: () => reply(500, { key: 'client-failed', args: [] }),
  })
  await connect()
  await step(5000)
  expect(
    bff.calls.filter((c) => c.method === 'GET' && c.path === '/api/hf/account'),
    'the poll is in flight',
  ).toHaveLength(2)
  fireEvent.click(
    within(panelOf()!).getByRole('button', { name: en('hf-cancel') }),
  )
  await flush()
  await step(11_000)
  poll.reject(new TypeError('Failed to fetch'))
  await flush()
  expect(panelOf(), 'the panel still waits').not.toBeNull()
  expect(noticeOf(), 'no line: the read was overtaken').toBeNull()
})

test('63 SL.11: a new Connect after a Cancel that closed the panel opens it with no line, the 202 being the good answer', async () => {
  const cancelRead = gate()
  await open(
    seq(IDLE, FAIL.reject!, FAIL.reject!, FAIL.reject!, cancelRead.answer),
  )
  await connect()
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  fireEvent.click(
    within(panelOf()!).getByRole('button', { name: en('hf-cancel') }),
  )
  await flush()
  expect(panelOf(), 'the panel closed').toBeNull()
  await connect()
  expect(panelOf(), 'a new panel').not.toBeNull()
  expect(region(), 'its region').not.toBeNull()
  expect(region()!.children, 'no line in the new panel').toHaveLength(0)
})

// ── SL.11: said once, no focus ──────────────────────────────────────────

test('63 SL.11: the line is said once: the same node and text while the reads keep failing, and it is a status, not an alert', async () => {
  const { drawn } = await open(seq(IDLE, FAIL.reject!))
  await step(3000)
  const connected = await connect()
  await step(15_000)
  const first = noticeOf()
  expect(first, 'the line at 15 s').not.toBeNull()
  await step(5000)
  expect(noticeOf(), 'the same node at 20 s').toBe(first)
  await step(10_000)
  expect(noticeOf(), 'the same node at 30 s').toBe(first)
  expect(sentenceOf()).toBe(en('stale-state', shownOf(connected)))
  expect(drawn.getTime(), 'the mount came before the press').toBeLessThan(
    connected.getTime(),
  )
  expect(region()!.getAttribute('role'), 'a status').toBe('status')
  expect(region()!.closest('[role="alert"]'), 'no alert').toBeNull()
})

test('63 SL.11: the line takes no focus: Cancel keeps it, and the section status keeps its text', async () => {
  await open(seq(IDLE, FAIL.reject!))
  await connect()
  const cancel = within(panelOf()!).getByRole('button', {
    name: en('hf-cancel'),
  })
  act(() => cancel.focus())
  const status = section().querySelector('p.boot-status')
  const before = status?.textContent
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  expect(document.activeElement, 'the focus stays on Cancel').toBe(cancel)
  expect(
    section().querySelector('p.boot-status')?.textContent,
    'the status unchanged',
  ).toBe(before)
})

test('63 SL.12 (jsdom part): the line is the Notice: the icon and one span holding the sentence', async () => {
  await open(seq(IDLE, FAIL.reject!))
  await connect()
  await step(15_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  const notice = noticeOf()!
  expect(notice.querySelector('svg'), 'the triangle icon').not.toBeNull()
  expect(notice.querySelectorAll('span'), 'one span of text').toHaveLength(1)
  expect(sentenceOf(), 'the words, the icon adds to them').not.toBe('')
})
