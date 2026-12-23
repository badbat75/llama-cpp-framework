// fe/src/DownloadsStale63.test.tsx
// Brief 63 (fe/briefs/63-stale-state.md), slice SL3, the Download panel of the
// Models list: the stale-state line (SL.10). "63 SL.n" is the brief's criterion
// n. The poll is GET /api/downloads, every 2 s while the job shown runs or a
// start shows (brief 48 section B, brief 50); the clock is fake for the timers
// and for Date, so every moment is exact. A start is driven through the create
// form (brief 48, CM7a) on real timers, then the clock is switched on.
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
  HF_FILES,
  HF_REPO,
  isHidden,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
} from './test/bff.ts'

type Answer = () => Promise<Response>

const JOB = 'dl00000001'
const JOB_NAME = 'qwen4-35b'
const JOB_REPO = 'ggml-org/Qwen4-35B-A3B-GGUF'
const DONE = 13207024435
const TOTAL = 52613349376
/** The figures line of DONE of TOTAL: fileSize's GiB and the whole percent. */
const FIGURES = '12.3 GiB of 49.0 GiB (25 %)'
const SAME_DAY = new Date(2026, 11, 10, 12, 0, 0)
const DEFAULT_INDEX = HF_FILES.indexOf(HF_FILES.find((f) => f.default)!)
const MODEL_PROFILES = [
  {
    id: 'Qwen3-27B',
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    model: '/var/lib/llama.cpp/models/qwen/Qwen3-27B-Q8_0.gguf',
  },
]

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Answers ─────────────────────────────────────────────────────────────

/** One job of GET /api/downloads, as the bff answers it (api-contract.md). */
function job(
  state: string,
  extra: Record<string, unknown> = {},
): Record<string, unknown> {
  return {
    job: JOB,
    state,
    name: JOB_NAME,
    repo: JOB_REPO,
    done: DONE,
    total: TOTAL,
    profile: null,
    error: null,
    ...extra,
  }
}

/** A good read: the jobs given, in start order. */
function list(...jobs: Record<string, unknown>[]): Answer {
  return () => Promise.resolve(reply(200, { jobs }))
}

/** The failed reads: a rejection, or a status other than 2xx and 401. */
const FAIL: Record<string, Answer> = {
  reject: () => Promise.reject(new TypeError('Failed to fetch')),
  error: () => Promise.resolve(reply(500, { key: 'client-failed', args: [] })),
  forbidden: () =>
    Promise.resolve(reply(403, { key: 'client-forbidden', args: [] })),
  unavailable: () =>
    Promise.resolve(reply(503, { key: 'client-unavailable', args: [] })),
}

/** The poll's 401: the session is gone (48.20). */
const UNAUTHORIZED: Answer = () =>
  Promise.resolve(reply(401, { key: 'session-required', args: [] }))

/** The answers in turn; the last one again after. */
function seq(...answers: Answer[]): Answer {
  let i = 0
  return () => {
    const a = answers[Math.min(i, answers.length - 1)]!
    i += 1
    return a()
  }
}

/** `n` copies of one answer. */
const times = (n: number, a: Answer): Answer[] =>
  Array.from({ length: n }, () => a)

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

/** The Download panel, once it shows. */
const panel = (): HTMLElement | null =>
  main().querySelector<HTMLElement>('section.download-panel')

/** The stale-state region of the panel: always present while it shows (SL.10). */
const region = (): HTMLElement | null =>
  panel()?.querySelector<HTMLElement>('div.stale-state[role="status"]') ?? null

/** The line in the region, or null while it is empty. */
const noticeOf = (): HTMLElement | null =>
  region()?.querySelector<HTMLElement>('p.notice') ?? null

/** The line's sentence, as the page shows it. */
const sentenceOf = (): string =>
  noticeOf()?.querySelector('span')?.textContent?.trim() ?? ''

const timeOf = (): HTMLTimeElement | null =>
  noticeOf()?.querySelector<HTMLTimeElement>('span time') ?? null

/** The panel's one status line (its own role=status paragraph). */
const statusText = (): string =>
  panel()?.querySelector('p[role="status"]')?.textContent?.trim() ?? ''

/** The moment as brief 63 decision 10 shows it: the time alone on today's date. */
function shownOf(d: Date): string {
  return d.toDateString() === new Date().toDateString()
    ? d.toLocaleTimeString(undefined, { timeStyle: 'medium' })
    : d.toLocaleString(undefined, { dateStyle: 'medium', timeStyle: 'short' })
}

/**
 * The Models list on the fake clock, with the panel's reads answered by
 * `downloads`. The clock is set before the page's first draw, so the mount
 * read is the last good answer at `SAME_DAY`.
 */
async function openList(downloads: Answer, options: BffOptions = {}) {
  const bff = fakeBff({ modelProfiles: MODEL_PROFILES, downloads, ...options })
  exactClock()
  vi.setSystemTime(SAME_DAY)
  startAt('#/profiles/model')
  render(<App />)
  for (let i = 0; i < 50 && panel() === null; i++) await flush()
  return { bff, drawn: new Date(Date.now()) }
}

// ── Start helpers (real timers for the form, then the clock) ────────────

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  dialogs.restore()
})

/** Presses an element the way a user does: focus, then click. */
function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The quants' radios of the open quant fieldset. */
function quantRadios(form: HTMLElement): HTMLInputElement[] {
  const groups = [...form.querySelectorAll('fieldset')].filter(
    (f) =>
      (f.querySelector('legend')?.textContent ?? '').trim() ===
        en('hf-quant-legend') && !isHidden(f),
  )
  expect(groups, 'one open quant fieldset').toHaveLength(1)
  return within(groups[0]!)
    .getAllByRole('radio')
    .map((r) => r as HTMLInputElement)
}

/**
 * Starts a download through the create form (CM7a) and stops at its create
 * button, on real timers. The clock is switched on by the caller.
 */
async function fillForm(): Promise<HTMLElement> {
  const m = main()
  await within(m).findByRole('table', { name: en('model-profiles-title') })
  press(within(m).getByRole('button', { name: en('model-profiles-new') }))
  const form = await within(m).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  press(
    within(form).getByRole('radio', {
      name: en('model-source-hf'),
    }) as HTMLInputElement,
  )
  const repo = await within(form).findByRole('textbox', {
    name: en('model-profile-hf-repo'),
  })
  fireEvent.change(repo, { target: { value: HF_REPO } })
  press(within(form).getByRole('button', { name: en('hf-show-quants') }))
  await waitFor(() =>
    expect(quantRadios(form).length, 'the quants are listed').toBeGreaterThan(
      0,
    ),
  )
  press(quantRadios(form)[DEFAULT_INDEX]!)
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    { target: { value: 'my-gemma' } },
  )
  return form
}

/**
 * The start the create form makes: its 202 is the good answer at `started`,
 * the list's first read answered `[]`, and the reads after it fail (the
 * starting panel keeps polling).
 */
async function startDownload(options: BffOptions = {}) {
  const bff = fakeBff({
    modelProfiles: MODEL_PROFILES,
    downloads: seq(list(), FAIL.reject!),
    ...options,
  })
  startAt('#/profiles/model')
  render(<App />)
  const form = await fillForm()
  exactClock()
  await step(3000)
  const started = new Date(Date.now())
  press(form.querySelector<HTMLElement>('#create-button')!)
  await flush()
  return { bff, started }
}

// ── SL.10: place ────────────────────────────────────────────────────────

test('63 SL.10: the region sits in section.download-panel right after the figures line and before Cancel', async () => {
  await openList(list(job('running')))
  const p = panel()!
  expect(p, 'the download panel').not.toBeNull()
  const r = region()
  expect(r, 'the stale-state region').not.toBeNull()
  expect(r!.parentElement, 'a child of the panel').toBe(p)
  expect(r!.previousElementSibling?.tagName, 'after a paragraph').toBe('P')
  expect(
    r!.previousElementSibling?.textContent,
    'right after the figures line',
  ).toBe(FIGURES)
  const cancel = within(p).getByRole('button', { name: en('download-cancel') })
  expect(
    r!.compareDocumentPosition(cancel) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before Cancel',
  ).toBeTruthy()
  expect(r!.children, 'empty while fresh').toHaveLength(0)
})

test('63 SL.10: the starting panel puts the region after its waiting line and before Cancel', async () => {
  await startDownload()
  const p = panel()!
  expect(p, 'the starting panel').not.toBeNull()
  const r = region()
  expect(r, 'the stale-state region').not.toBeNull()
  expect(r!.parentElement, 'a child of the panel').toBe(p)
  expect(
    r!.previousElementSibling?.textContent,
    'right after the starting line',
  ).toBe(en('download-progress-starting'))
  const cancel = within(p).getByRole('button', { name: en('download-cancel') })
  expect(
    r!.compareDocumentPosition(cancel) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before Cancel',
  ).toBeTruthy()
})

// ── SL.10: good and failed reads ────────────────────────────────────────

test('63 SL.10: good reads at 2 to 16 s keep the region empty', async () => {
  await openList(list(job('running')))
  await step(16_000)
  expect(region(), 'the region is still there').not.toBeNull()
  expect(region()!.children, 'empty after good reads').toHaveLength(0)
})

test("63 SL.10: failed reads at 2 to 14 s show nothing; the one at 16 s shows the line with the last good answer's moment", async () => {
  const { drawn } = await openList(seq(list(job('running')), FAIL.reject!))
  await step(14_000)
  expect(noticeOf(), 'no line at 14 s').toBeNull()
  await step(2000)
  expect(noticeOf(), 'the line at 16 s').not.toBeNull()
  expect(sentenceOf()).toBe(en('stale-state', shownOf(drawn)))
  expect(timeOf()!.getAttribute('dateTime')).toBe(drawn.toISOString())
})

test.each([
  ['a rejection', 'reject'],
  ['a 500', 'error'],
  ['a 403', 'forbidden'],
  ['a 503', 'unavailable'],
] as const)(
  '63 SL.10: a failed read (%s) shows the line at 16 s, not at 14 s',
  async (_label, failure) => {
    await openList(seq(list(job('running')), FAIL[failure]!))
    await step(14_000)
    expect(noticeOf(), 'no line at 14 s').toBeNull()
    await step(2000)
    expect(noticeOf(), 'the line at 16 s').not.toBeNull()
  },
)

test('63 SL.10: a start 202 is a good answer: no line 14 s after it, the line at 16 s with the 202 moment', async () => {
  const { started } = await startDownload()
  await step(14_000)
  expect(noticeOf(), 'no line at 14 s after the start').toBeNull()
  await step(2000)
  expect(noticeOf(), 'the line at 16 s after the start').not.toBeNull()
  expect(sentenceOf()).toBe(en('stale-state', shownOf(started)))
  expect(timeOf()!.getAttribute('dateTime')).toBe(started.toISOString())
})

// ── SL.10: a 401 and the job that ends ──────────────────────────────────

test('63 SL.10: a 401 stops the poll with download-poll-stopped, and the line does not show at 16 s', async () => {
  await openList(
    seq(list(job('running')), ...times(7, FAIL.reject!), UNAUTHORIZED),
  )
  await step(16_000)
  expect(statusText(), 'the poll-stopped sentence').toBe(
    en('download-poll-stopped'),
  )
  expect(noticeOf(), 'no line: the 401 says it').toBeNull()
  expect(region(), 'the region is there').not.toBeNull()
  expect(region()!.children, 'the region empties').toHaveLength(0)
  await step(20_000)
  expect(noticeOf(), 'still no line later').toBeNull()
})

test.each<[string, Record<string, unknown>[]]>([
  ['done', [job('done')]],
  ['failed', [job('failed')]],
  ['cancelled', [job('cancelled')]],
  ['gone', []],
])(
  '63 SL.10: a line showing goes when the job is %s (the panel stops polling)',
  async (_label, jobs) => {
    await openList(
      seq(list(job('running')), ...times(8, FAIL.reject!), list(...jobs)),
    )
    await step(16_000)
    expect(noticeOf(), 'the line shows at 16 s').not.toBeNull()
    await step(2000)
    expect(noticeOf(), 'the line goes with the new state at 18 s').toBeNull()
    expect(region(), 'the region stays').not.toBeNull()
  },
)

// ── SL.10: said once, no focus, the Notice ──────────────────────────────

test('63 SL.10: the line is said once: the same node and text while the reads keep failing, and it is a status, not an alert', async () => {
  const { drawn } = await openList(seq(list(job('running')), FAIL.reject!))
  await step(16_000)
  const first = noticeOf()
  expect(first, 'the line at 16 s').not.toBeNull()
  await step(4000)
  expect(noticeOf(), 'the same node at 20 s').toBe(first)
  await step(10_000)
  expect(noticeOf(), 'the same node at 30 s').toBe(first)
  expect(sentenceOf()).toBe(en('stale-state', shownOf(drawn)))
  expect(region()!.getAttribute('role'), 'a status').toBe('status')
  expect(region()!.closest('[role="alert"]'), 'no alert').toBeNull()
})

test('63 SL.10: the line takes no focus: Cancel keeps it, and the status keeps its text', async () => {
  await openList(seq(list(job('running')), FAIL.reject!))
  const cancel = within(panel()!).getByRole('button', {
    name: en('download-cancel'),
  })
  act(() => cancel.focus())
  const before = statusText()
  await step(16_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  expect(document.activeElement, 'the focus stays on Cancel').toBe(cancel)
  expect(statusText(), 'the status unchanged').toBe(before)
})

test('63 SL.12 (jsdom part): the line is the Notice: the icon and one span holding the sentence', async () => {
  await openList(seq(list(job('running')), FAIL.reject!))
  await step(16_000)
  expect(noticeOf(), 'the line shows').not.toBeNull()
  const notice = noticeOf()!
  expect(notice.querySelector('svg'), 'the triangle icon').not.toBeNull()
  expect(notice.querySelectorAll('span'), 'one span of text').toHaveLength(1)
  expect(sentenceOf(), 'the words, the icon adds to them').not.toBe('')
})

// ── SL.10: the guards of a read the panel does not poll ─────────────────

test('63 SL.10: a 401 on a line showing goes with it: the poll-stopped sentence stands alone (decision 9)', async () => {
  await openList(
    seq(list(job('running')), ...times(8, FAIL.reject!), UNAUTHORIZED),
  )
  await step(16_000)
  expect(noticeOf(), 'the line shows at 16 s').not.toBeNull()
  await step(2000)
  expect(statusText(), 'the poll-stopped sentence').toBe(
    en('download-poll-stopped'),
  )
  expect(noticeOf(), 'the line went with the 401').toBeNull()
  expect(region(), 'the region stays, empty').not.toBeNull()
})

test.each([
  ['a rejection', 'reject'],
  ['a 500', 'error'],
] as const)(
  '63 SL.10: a read after a Discard of a failed job that fails (%s) shows no line 16 s after the last good answer: the panel is not polling',
  async (_label, failure) => {
    const { bff } = await openList(seq(list(job('failed')), FAIL[failure]!), {
      downloadDiscard: () => reply(500, { key: 'client-failed', args: [] }),
    })
    expect(panel(), 'the failed job shows its panel').not.toBeNull()
    await step(16_000)
    press(
      within(panel()!).getByRole('button', { name: en('download-discard') }),
    )
    await flush()
    expect(
      bff.calls.filter(
        (c) => c.method === 'GET' && c.path === '/api/downloads',
      ),
      'the mount read and the read the Discard made',
    ).toHaveLength(2)
    expect(noticeOf(), 'no line: nothing is polled').toBeNull()
  },
)
