// fe/src/LogFollow71c.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part C (LG.21 to LG.33): Follow.
// "LG.n" is the brief's criterion n. The wire is the bff's (logs.rs
// `lines_chunk`, GAP_CHUNK, HEARTBEAT_CHUNK; test/stream.ts). Not pinned here
// (jsdom draws no boxes, applies no sheet): the look of the switch, the gap
// row and the jump button, real scrolling, the box's smooth or instant
// scroll. Scroll geometry is stubbed on the box element.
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
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { declOf, parts, rulesOf } from './test/css.ts'
import { en, fakeBff, reply, startAt } from './test/bff.ts'
import {
  fakeStream,
  GAP_EVENT,
  HEARTBEAT,
  linesEvent,
  RESTARTED_EVENT,
} from './test/stream.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(document, 'hidden')
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Line = { time: string | null; text: string }

const line = (text: string, time = '2026-12-10T12:00:01Z'): Line => ({
  time,
  text,
})
const many = (n: number, from = 0): Line[] =>
  Array.from({ length: n }, (_, i) => line(`n${from + i}`))

const LINES: Line[] = [line('alpha'), line('beta')]

const tail =
  (lines: Line[], cursor: string | null = 'c1') =>
  () =>
    reply(200, { lines, cursor, truncated: false })

type Stream = ReturnType<typeof fakeStream>
/** What the next stream request is answered with. */
type StreamAnswer = (
  init: RequestInit | undefined,
) => Response | Promise<Response>
type Asked = {
  path: string
  cursor: string | null
  signal: AbortSignal | undefined
}

/** The fake bff with the tail and the stream. Tail reads take `tails` in turn,
 * stream requests take `answers` in turn (the last one of each repeats); a
 * stream with no answer left is a fresh open fake. */
function wire(tails: (() => Response)[], answers: StreamAnswer[]) {
  const bff = fakeBff({})
  const streams: Stream[] = []
  const asked: Asked[] = []
  const tailReads: string[] = []
  const inner = bff.fetch
  let t = 0
  let s = 0
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      if (path.endsWith('/stream')) {
        const headers = new Headers(
          init?.headers ??
            (input instanceof Request ? input.headers : undefined),
        )
        asked.push({
          path,
          cursor: headers.get('Last-Event-ID'),
          signal: init?.signal ?? undefined,
        })
        const answer = answers[s++]
        if (answer !== undefined) return Promise.resolve(answer(init))
        return Promise.resolve(open()(init))
      }
      tailReads.push(path)
      return Promise.resolve(tails[Math.min(t++, tails.length - 1)]!())
    }),
  )
  function open(): StreamAnswer {
    return (init) => {
      const stream = fakeStream()
      streams.push(stream)
      return stream.respond(init)
    }
  }
  return { bff, streams, asked, tailReads, open }
}

const refuse =
  (status: number, key: string): StreamAnswer =>
  () =>
    reply(status, { key, args: [] })

const main = () => screen.getByRole('main')
const box = () => document.querySelector<HTMLElement>('.logs-box')
const statusText = () => main().querySelector('p.logs-status')!.textContent
const alertText = () => main().querySelector('p.logs-alert')!.textContent
const follow = () =>
  within(main()).getByRole('switch', {
    name: en('logs-follow'),
  }) as HTMLInputElement
const texts = () =>
  Array.from(box()!.querySelectorAll('.log-line')).map(
    (l) => l.lastElementChild!.textContent,
  )
const jump = () =>
  within(main()).queryByRole('button', {
    name: new RegExp(`^${en('logs-jump')}`),
  })

async function opened(
  options: {
    tails?: (() => Response)[]
    answers?: StreamAnswer[]
    hash?: string
  } = {},
) {
  startAt(options.hash ?? '#/logs/manager')
  const ctx = wire(options.tails ?? [tail(LINES)], options.answers ?? [])
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await waitFor(() => expect(box()).not.toBeNull())
  return ctx
}

/** Turns Follow on and waits for the stream's 200 to be taken. */
async function following(options: Parameters<typeof opened>[0] = {}) {
  const ctx = await opened(options)
  fireEvent.click(follow())
  await waitFor(() => expect(statusText()).toBe(en('logs-follow-started')))
  return { ...ctx, stream: ctx.streams[0]! }
}

/** Writes to a stream inside act. */
async function push(stream: Stream, ...chunks: string[]) {
  await act(async () => {
    for (const c of chunks) stream.send(c)
  })
}

/** Advances the fake clock (and the stream's microtasks) inside act. */
async function tick(ms = 0) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
}

async function settle() {
  for (let i = 0; i < 20; i++) await tick(0)
}

/** The box's geometry: 20 px a row, a 100 px window, both changeable;
 * `top` is clamped as a browser clamps it. It opens at the end, with one
 * scroll event there, so the page has seen these sizes before a test
 * scrolls. */
function geometry() {
  const el = box()!
  let top = 0
  let row = 20
  let view = 100
  const height = () => el.querySelectorAll('.log-line').length * row
  const clamp = (v: number) => Math.max(0, Math.min(v, height() - view))
  Object.defineProperties(el, {
    scrollHeight: { configurable: true, get: height },
    clientHeight: { configurable: true, get: () => view },
    scrollTop: {
      configurable: true,
      get: () => (top = clamp(top)),
      set: (v: number) => {
        top = clamp(v)
      },
    },
    scrollTo: {
      configurable: true,
      value: (a: ScrollToOptions | number, b?: number) => {
        top = clamp(typeof a === 'number' ? (b ?? 0) : (a.top ?? top))
      },
    },
  })
  top = clamp(height())
  fireEvent.scroll(el)
  return {
    set(v: number) {
      top = clamp(v)
      fireEvent.scroll(el)
    },
    /** The box's own height changes (a window resize): no scroll of anyone. */
    view(v: number) {
      view = v
    },
    /** The content's height changes (the lines wrap anew). */
    row(v: number) {
      row = v
    },
    get top() {
      return (top = clamp(top))
    },
    get end() {
      return height() - view
    },
  }
}

function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  Object.defineProperty(document, 'hidden', {
    configurable: true,
    get: () => state === 'hidden',
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

// ── LG.21 The switch ────────────────────────────────────────────────────

test('LG.21: the Follow switch is in the toolbar after the filter and before Download, Off at arrival, its word hidden, no stream asked', async () => {
  const { asked } = await opened()
  const sw = follow()
  expect(sw.checked).toBe(false)
  const tools = main().querySelector('.logs-tools')!
  expect(tools.contains(sw)).toBe(true)
  const after = (a: Element, b: Element) =>
    a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING
  expect(after(tools.querySelector('input[type="search"]')!, sw)).toBeTruthy()
  expect(
    after(
      sw,
      within(main()).getByRole('button', { name: en('logs-download') }),
    ),
  ).toBeTruthy()
  const word = within(main()).getByText(en('logs-follow-off'))
  expect(word.getAttribute('aria-hidden')).toBe('true')
  expect(after(sw, word)).toBeTruthy()
  expect(asked).toEqual([])
})

test('LG.21: while the tail is pending the switch is aria-disabled and a press opens nothing', async () => {
  startAt('#/logs/manager')
  let answer!: (r: Response) => void
  const pending = new Promise<Response>((r) => {
    answer = r
  })
  const { asked } = wire([() => pending as unknown as Response], [])
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  const sw = await waitFor(follow)
  expect(sw.getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(sw)
  expect(sw.checked).toBe(false)
  expect(asked).toEqual([])
  await act(async () => {
    answer(tail(LINES)())
  })
  await waitFor(() => expect(follow().getAttribute('aria-disabled')).toBeNull())
})

test('LG.21, LG.32: picking another log closes the stream and the switch is Off there', async () => {
  const { stream, asked } = await following()
  fireEvent.click(
    within(
      screen.getByRole('navigation', { name: en('logs-picker') }),
    ).getByRole('link', { name: en('logs-name-web') }),
  )
  await within(main()).findByRole('heading', {
    level: 1,
    name: en('logs-title', en('logs-name-web')),
  })
  await waitFor(() => expect(stream.closed).toBe(true))
  await waitFor(() => expect(box()).not.toBeNull())
  expect(follow().checked).toBe(false)
  expect(asked).toHaveLength(1)
})

// ── LG.22 Turning it on ─────────────────────────────────────────────────

test.each([
  ['#/logs/manager', '/api/logs/manager/stream', 'c1'],
  ['#/logs/instance/coder', '/api/logs/instance/coder/stream', 'c1'],
  ['#/logs/manager', '/api/logs/manager/stream', null],
])(
  'LG.22: Follow on %s asks %s with Last-Event-ID = the tail cursor (%s)',
  async (hash, path, cursor) => {
    const { asked } = await following({
      hash,
      tails: [tail(LINES, cursor)],
    })
    expect(asked.map((a) => [a.path, a.cursor])).toEqual([[path, cursor]])
    expect(follow().checked).toBe(true)
    expect(within(main()).getByText(en('logs-follow-on'))).toBeTruthy()
  },
)

test('LG.22: logs-follow-started is said on the 200, not before it', async () => {
  let answer!: (r: Response) => void
  let init: RequestInit | undefined
  await opened({
    answers: [
      (i) => {
        init = i
        return new Promise<Response>((r) => {
          answer = r
        })
      },
    ],
  })
  fireEvent.click(follow())
  await waitFor(() => expect(init).toBeDefined())
  expect(statusText()).toBe('')
  await act(async () => {
    answer(fakeStream().respond(init))
  })
  await waitFor(() => expect(statusText()).toBe(en('logs-follow-started')))
})

test('LG.22: an event split across chunks and a heartbeat comment are read as the standard says', async () => {
  const { stream } = await following()
  const event = linesEvent('c2', [line('split across')])
  await push(stream, HEARTBEAT, event.slice(0, 9))
  await push(stream, event.slice(9, 30))
  await push(stream, event.slice(30) + HEARTBEAT)
  await waitFor(() =>
    expect(texts()).toEqual(['alpha', 'beta', 'split across']),
  )
})

test('LG.22: no answer within 15 s is logs-follow-failed, the switch Off', async () => {
  let init: RequestInit | undefined
  await opened({
    answers: [
      (i) => {
        init = i
        return new Promise<Response>((_, reject) => {
          i?.signal?.addEventListener('abort', () =>
            reject(i.signal?.reason as Error),
          )
        })
      },
    ],
  })
  vi.useFakeTimers()
  fireEvent.click(follow())
  await settle()
  await tick(14_900)
  expect(init?.signal?.aborted).toBe(false)
  await tick(200)
  await settle()
  expect(alertText()).toBe(en('logs-follow-failed'))
  expect(follow().checked).toBe(false)
})

test('LG.22: once the headers arrived the stream has no time limit', async () => {
  const { streams } = await opened()
  vi.useFakeTimers()
  fireEvent.click(follow())
  await settle()
  await tick(120_000)
  expect(streams[0]!.closed).toBe(false)
  expect(follow().checked).toBe(true)
  await push(streams[0]!, linesEvent('c2', [line('late')]))
  await settle()
  expect(texts()).toContain('late')
})

// ── LG.23 A lines event ─────────────────────────────────────────────────

test('LG.23: the lines are appended with their date row, and a restarted event does not end Follow', async () => {
  const { stream } = await following()
  await push(
    stream,
    linesEvent('c2', [line('gamma', '2026-12-12T12:00:03Z')]),
    RESTARTED_EVENT,
    linesEvent('c3', [line('delta', '2026-12-12T12:00:04Z')]),
  )
  await waitFor(() =>
    expect(texts()).toEqual(['alpha', 'beta', 'gamma', 'delta']),
  )
  expect(box()!.querySelectorAll('.log-day')).toHaveLength(2)
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
})

test('LG.23: arriving lines are matched by the filter and leave its status alone (LG.30)', async () => {
  const { stream } = await following()
  fireEvent.change(within(main()).getByRole('searchbox'), {
    target: { value: 'alp' },
  })
  const count = en('logs-filter-count', '1', '2')
  await waitFor(() => expect(statusText()).toBe(count))
  await push(stream, linesEvent('c2', [line('alpine'), line('omega')]))
  await waitFor(() => expect(texts()).toEqual(['alpha', 'alpine']))
  expect(statusText()).toBe(count)
})

test('LG.10, LG.23: an empty log says Follow brings the new lines; they replace the message and bring the filter', async () => {
  const { streams } = await opened({ tails: [tail([], null)] })
  expect(box()!.textContent).toBe(en('logs-empty'))
  fireEvent.click(follow())
  await waitFor(() => expect(streams).toHaveLength(1))
  await push(streams[0]!, linesEvent('c2', [line('first')]))
  await waitFor(() => expect(texts()).toEqual(['first']))
  expect(box()!.textContent).not.toContain(en('logs-empty'))
  expect(within(main()).getByRole('searchbox')).toBeTruthy()
})

// ── LG.24, LG.25 The reader's place ─────────────────────────────────────

test('LG.24: a box at its end, or within 24 px of it, follows the new lines and shows no Jump', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(g.end - 24)
  await push(stream, linesEvent('c2', many(3, 20)))
  await waitFor(() => expect(g.top).toBe(g.end))
  expect(jump()).toBeNull()
})

test('LG.24, LG.25: a box scrolled up keeps its view; Jump counts the new lines, goes to the end and focuses the box', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(100)
  await push(stream, linesEvent('c2', many(2, 20)))
  await push(stream, linesEvent('c3', many(1, 22)))
  await waitFor(() =>
    expect(jump()?.textContent).toBe(
      `${en('logs-jump')}${en('logs-jump-count', '3')}`,
    ),
  )
  expect(g.top).toBe(100)
  const button = jump()!
  expect(
    box()!.compareDocumentPosition(button) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
  expect(box()!.contains(button)).toBe(false)
  expect(button.classList.contains('secondary')).toBe(true)
  expect(button.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  expect(button.querySelector('span')?.textContent).toBe(
    en('logs-jump-count', '3'),
  )
  expect(statusText()).toBe(en('logs-follow-started'))
  fireEvent.click(button)
  await waitFor(() => {
    expect(jump()).toBeNull()
    expect(document.activeElement).toBe(box())
  })
  expect(g.top).toBe(g.end)
})

test('LG.24: scrolling back to the end by hand sets the count to 0', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(0)
  await push(stream, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(jump()).not.toBeNull())
  g.set(g.end)
  await waitFor(() => expect(jump()).toBeNull())
  g.set(0)
  await push(stream, linesEvent('c3', many(1, 22)))
  await waitFor(() =>
    expect(jump()?.textContent).toContain(en('logs-jump-count', '1')),
  )
})

// ── LG.26 Gap ───────────────────────────────────────────────────────────

test('LG.26: a gap event puts a row before the lines that follow, with its icon, and says nothing', async () => {
  const { stream } = await following()
  await push(stream, GAP_EVENT, linesEvent('c2', [line('after the gap')]))
  await waitFor(() => expect(texts()).toContain('after the gap'))
  const gap = box()!.querySelector('.log-gap')!
  expect(gap).not.toBeNull()
  expect(gap.textContent).toBe(en('logs-gap'))
  expect(gap.querySelector('svg')?.getAttribute('aria-hidden')).toBe('true')
  const rows = Array.from(box()!.querySelectorAll('.log-line, .log-gap')).map(
    (r) => (r === gap ? 'GAP' : r.lastElementChild!.textContent),
  )
  expect(rows).toEqual(['alpha', 'beta', 'GAP', 'after the gap'])
  expect(gap.closest('[role="alert"], [role="status"], [role="log"]')).toBe(
    null,
  )
  expect(statusText()).toBe(en('logs-follow-started'))
})

// ── LG.27, LG.28 Refusals ───────────────────────────────────────────────

test('LG.27: 400 log-bad-cursor reads the tail again and opens once more with the new cursor, silently', async () => {
  const { asked, tailReads, streams } = await opened({
    tails: [tail(LINES, 'old'), tail([line('fresh')], 'new')],
    answers: [refuse(400, 'log-bad-cursor')],
  })
  fireEvent.click(follow())
  await waitFor(() => expect(streams).toHaveLength(1))
  await waitFor(() => expect(texts()).toEqual(['fresh']))
  expect(asked.map((a) => a.cursor)).toEqual(['old', 'new'])
  expect(tailReads).toHaveLength(2)
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
})

test('LG.27: a second 400 in a row turns Follow off with logs-follow-failed', async () => {
  const { asked } = await opened({
    answers: [refuse(400, 'log-bad-cursor'), refuse(400, 'log-bad-cursor')],
  })
  fireEvent.click(follow())
  await waitFor(() => expect(alertText()).toBe(en('logs-follow-failed')))
  expect(follow().checked).toBe(false)
  expect(asked).toHaveLength(2)
})

test.each<[string, StreamAnswer, string]>([
  ['429', refuse(429, 'log-streams-full'), 'api-log-streams-full'],
  ['503', refuse(503, 'log-unavailable'), 'api-log-unavailable'],
  ['404', refuse(404, 'log-unknown'), 'api-log-unknown'],
  ['502', refuse(502, 'client-other'), 'logs-follow-failed'],
  ['an unknown answer', refuse(500, 'nonsense'), 'logs-follow-failed'],
  [
    'a network failure',
    () => Promise.reject(new TypeError('offline')),
    'logs-follow-failed',
  ],
])(
  'LG.28: %s turns Follow off, says why in the alert, keeps the lines and the focus',
  async (_name, answer, key) => {
    await opened({ answers: [answer] })
    follow().focus()
    fireEvent.click(follow())
    await waitFor(() => expect(alertText()).toBe(en(key)))
    expect(follow().checked).toBe(false)
    expect(texts()).toEqual(['alpha', 'beta'])
    expect(document.activeElement).toBe(follow())
    expect(statusText()).toBe('')
  },
)

test('LG.28: 401 on the stream shows the sign-in', async () => {
  await opened({ answers: [refuse(401, 'session-required')] })
  fireEvent.click(follow())
  expect(
    await within(main()).findByRole('button', { name: en('signin-submit') }),
  ).toBeTruthy()
})

test('LG.28: 403 session-not-administrator on the stream takes the removed path', async () => {
  await opened({ answers: [refuse(403, 'session-not-administrator')] })
  fireEvent.click(follow())
  expect(await within(main()).findByText(en('session-revoked'))).toBeTruthy()
})

// ── LG.29 Cap ───────────────────────────────────────────────────────────

test('LG.29: the page holds 2 000 lines, drops the oldest, says so first in the box and counts the held lines', async () => {
  const { stream } = await following({ tails: [tail(many(500))] })
  await push(stream, linesEvent('c2', many(1500, 500)))
  await waitFor(() => expect(texts()).toHaveLength(2000))
  expect(box()!.textContent).not.toContain(en('logs-dropped'))
  await push(stream, linesEvent('c3', many(3, 2000)))
  await waitFor(() => expect(texts()[1999]).toBe('n2002'))
  expect(texts()).toHaveLength(2000)
  expect(texts()[0]).toBe('n3')
  const note = box()!.querySelector('p, .log-line, .log-day, .log-gap')!
  expect(note.matches('p.logs-note')).toBe(true)
  expect(note.textContent).toBe(en('logs-dropped'))
  expect(statusText()).toBe(en('logs-follow-started'))
  fireEvent.change(within(main()).getByRole('searchbox'), {
    target: { value: 'n2002' },
  })
  await waitFor(() =>
    expect(statusText()).toBe(en('logs-filter-count', '1', '2000')),
  )
}, 30_000)

// ── LG.31 Lost ──────────────────────────────────────────────────────────

/** Following, with the clock faked from the press on. */
async function followingFake(answers: StreamAnswer[] = []) {
  const ctx = await opened({ answers })
  vi.useFakeTimers()
  fireEvent.click(follow())
  await settle()
  expect(statusText()).toBe(en('logs-follow-started'))
  return ctx
}

describe.each(['end', 'fail'] as const)('a stream that does %s', (how) => {
  test(`LG.31: ${how}: 2 s later it is opened once more with the cursor held, saying nothing`, async () => {
    const { streams, asked } = await followingFake()
    await push(streams[0]!, linesEvent('c2', [line('gamma')]))
    await push(streams[0]!, linesEvent(null, [line('no id')]))
    await settle()
    await act(async () => streams[0]![how]())
    await settle()
    await tick(1_900)
    expect(asked).toHaveLength(1)
    await tick(200)
    await settle()
    expect(asked.map((a) => a.cursor)).toEqual(['c1', 'c2'])
    expect(follow().checked).toBe(true)
    expect(alertText()).toBe('')
  })
})

test('LG.31: a second end within 30 s turns Follow off with logs-follow-lost', async () => {
  const { streams, asked } = await followingFake()
  await act(async () => streams[0]!.end())
  await tick(2_100)
  await settle()
  await tick(20_000)
  await act(async () => streams[1]!.end())
  await settle()
  expect(alertText()).toBe(en('logs-follow-lost'))
  expect(follow().checked).toBe(false)
  await tick(5_000)
  expect(asked).toHaveLength(2)
})

test('LG.31: a second end after 30 s is retried again', async () => {
  const { streams, asked } = await followingFake()
  await act(async () => streams[0]!.end())
  await tick(2_100)
  await settle()
  await tick(31_000)
  await act(async () => streams[1]!.end())
  await tick(2_100)
  await settle()
  expect(asked).toHaveLength(3)
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
})

test('LG.31: a reopen that fails turns Follow off with logs-follow-lost', async () => {
  const stream = fakeStream()
  await followingFakeWith(stream, refuse(502, 'client-other'))
  await act(async () => stream.end())
  await tick(2_100)
  await settle()
  expect(alertText()).toBe(en('logs-follow-lost'))
  expect(follow().checked).toBe(false)
})

test('LG.31: a reopen answered 401 shows the sign-in (the idle end)', async () => {
  const stream = fakeStream()
  await followingFakeWith(stream, refuse(401, 'session-required'))
  await act(async () => stream.end())
  await tick(2_100)
  await settle()
  expect(
    within(main()).getByRole('button', { name: en('signin-submit') }),
  ).toBeTruthy()
})

/** Following on `first`, the reopen answered with `then`. */
function followingFakeWith(
  first: ReturnType<typeof fakeStream>,
  then: StreamAnswer,
) {
  return followingFake([(init) => first.respond(init), then])
}

// ── LG.32, LG.33 Hidden tab, leaving, off ───────────────────────────────

test('LG.32: a hidden tab closes the stream, the switch stays On, and on return it reopens with the cursor held', async () => {
  const { stream, streams, asked } = await following()
  await push(stream, linesEvent('c2', [line('gamma')]))
  await waitFor(() => expect(texts()).toContain('gamma'))
  showTab('hidden')
  await waitFor(() => expect(stream.closed).toBe(true))
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
  expect(asked).toHaveLength(1)
  showTab('visible')
  await waitFor(() => expect(streams).toHaveLength(2))
  expect(asked[1]!.cursor).toBe('c2')
  expect(follow().checked).toBe(true)
  expect(texts()).toEqual(['alpha', 'beta', 'gamma'])
})

test('LG.32: leaving the log screen closes the stream', async () => {
  const { stream } = await following()
  await act(async () => {
    window.location.hash = '#/about'
  })
  await waitFor(() => expect(stream.closed).toBe(true))
})

test('LG.33: off closes the stream, keeps the lines and says logs-follow-stopped; on again resumes after the cursor', async () => {
  const { stream, streams, asked } = await following()
  await push(stream, linesEvent('c2', [line('gamma')]))
  await waitFor(() => expect(texts()).toContain('gamma'))
  fireEvent.click(follow())
  await waitFor(() => {
    expect(stream.closed).toBe(true)
    expect(statusText()).toBe(en('logs-follow-stopped'))
  })
  expect(follow().checked).toBe(false)
  expect(texts()).toEqual(['alpha', 'beta', 'gamma'])
  expect(alertText()).toBe('')
  fireEvent.click(follow())
  await waitFor(() => expect(streams).toHaveLength(2))
  expect(asked[1]!.cursor).toBe('c2')
})

test('LG.28, LG.33: the alert of a refusal is gone once Follow is turned on again', async () => {
  await opened({ answers: [refuse(429, 'log-streams-full')] })
  fireEvent.click(follow())
  await waitFor(() => expect(alertText()).toBe(en('api-log-streams-full')))
  fireEvent.click(follow())
  await waitFor(() => expect(statusText()).toBe(en('logs-follow-started')))
  expect(alertText()).toBe('')
})

// ── The review of Follow ────────────────────────────────────────────────

test('LG.31: a loss after it had opened takes logs-follow-started back (review)', async () => {
  const { streams } = await followingFake()
  await act(async () => streams[0]!.end())
  await tick(2_100)
  await settle()
  await act(async () => streams[1]!.end())
  await settle()
  expect(alertText()).toBe(en('logs-follow-lost'))
  expect(statusText()).not.toBe(en('logs-follow-started'))
})

test('LG.28, LG.31: a refused reopen takes logs-follow-started back (review)', async () => {
  const stream = fakeStream()
  await followingFakeWith(stream, refuse(502, 'client-other'))
  await act(async () => stream.end())
  await tick(2_100)
  await settle()
  expect(alertText()).toBe(en('logs-follow-lost'))
  expect(statusText()).not.toBe(en('logs-follow-started'))
})

test('LG.28: a refusal on the return of a hidden tab takes logs-follow-started back (review)', async () => {
  const stream = fakeStream()
  await opened({
    answers: [(init) => stream.respond(init), refuse(429, 'log-streams-full')],
  })
  fireEvent.click(follow())
  await waitFor(() => expect(statusText()).toBe(en('logs-follow-started')))
  showTab('hidden')
  await waitFor(() => expect(stream.closed).toBe(true))
  showTab('visible')
  await waitFor(() => {
    expect(alertText()).toBe(en('api-log-streams-full'))
    expect(statusText()).not.toBe(en('logs-follow-started'))
  })
})

/** Following, scrolled up, two new lines counted and the focus on Jump. */
async function onJump(answers: StreamAnswer[] = []) {
  const ctx = await opened({ tails: [tail(many(20))], answers })
  vi.useFakeTimers()
  fireEvent.click(follow())
  await settle()
  const g = geometry()
  g.set(0)
  await push(ctx.streams[0]!, linesEvent('c2', many(2, 20)))
  await settle()
  jump()!.focus()
  expect(document.activeElement).toBe(jump())
  return { ...ctx, g }
}

test('LG.25: Follow ending while the focus is on Jump moves the focus to the lines box (review)', async () => {
  const { streams } = await onJump()
  await act(async () => streams[0]!.end())
  await tick(2_100)
  await settle()
  await act(async () => streams[1]!.end())
  await settle()
  expect(follow().checked).toBe(false)
  expect(jump()).toBeNull()
  expect(document.activeElement).toBe(box())
})

test('LG.24, LG.25: the box scrolled to its end by the wheel while the focus is on Jump moves the focus to the box (review)', async () => {
  const { g } = await onJump()
  await act(async () => g.set(g.end))
  await settle()
  expect(jump()).toBeNull()
  expect(document.activeElement).toBe(box())
})

test('LG.22: a chunk split inside a UTF-8 character and inside a CRLF is read whole (review)', async () => {
  const { stream } = await following()
  const wire = new TextEncoder().encode(
    linesEvent('c2', [line('caf\u00e9 ok')]).replace(/\n/g, '\r\n'),
  )
  // 0xC3 0xA9 is the e acute: cut between its two bytes.
  const inChar = wire.indexOf(0xc3) + 1
  // The CR ending the data line: cut between it and its LF.
  const inCrlf = wire.length - 3
  expect([wire[inCrlf - 1], wire[inCrlf]]).toEqual([13, 10])
  for (const part of [
    wire.slice(0, inChar),
    wire.slice(inChar, inCrlf),
    wire.slice(inCrlf),
  ])
    await act(async () => stream.send(part))
  await waitFor(() =>
    expect(texts()).toEqual(['alpha', 'beta', 'caf\u00e9 ok']),
  )
  await push(stream, linesEvent('c3', [line('next')]))
  await waitFor(() => expect(texts()).toContain('next'))
})

test('LG.31, LG.32: the tab hidden during the 2 s wait opens no stream until it returns (review)', async () => {
  const { streams, asked } = await followingFake()
  await act(async () => streams[0]!.end())
  await tick(500)
  showTab('hidden')
  await tick(10_000)
  await settle()
  expect(asked).toHaveLength(1)
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
  showTab('visible')
  await tick(2_100)
  await settle()
  expect(asked.map((a) => a.cursor)).toEqual(['c1', 'c1'])
  expect(follow().checked).toBe(true)
})

// ── The browser review of Follow ────────────────────────────────────────

/** A ResizeObserver that reports when the test says so. Stubbed before the
 * page renders. */
function stubResize() {
  const live = new Set<{
    cb: ResizeObserverCallback
    targets: Set<Element>
  }>()
  vi.stubGlobal(
    'ResizeObserver',
    class {
      entry: { cb: ResizeObserverCallback; targets: Set<Element> }
      constructor(cb: ResizeObserverCallback) {
        this.entry = { cb, targets: new Set() }
        live.add(this.entry)
      }
      observe(el: Element) {
        this.entry.targets.add(el)
      }
      unobserve(el: Element) {
        this.entry.targets.delete(el)
      }
      disconnect() {
        this.entry.targets.clear()
      }
    },
  )
  return {
    /** The observed elements among the box and what it holds. */
    observed: () =>
      [...live]
        .flatMap((o) => [...o.targets])
        .filter((el) => box()!.contains(el)),
    /** Reports a size change of the observed elements `which` picks. */
    async report(which: (el: Element) => boolean) {
      await act(async () => {
        for (const o of live) {
          const entries = [...o.targets]
            .filter(which)
            .map((target) => ({ target }) as ResizeObserverEntry)
          if (entries.length > 0) o.cb(entries, {} as ResizeObserver)
        }
      })
    },
  }
}

const isBox = (el: Element) => el === box()
const inBox = (el: Element) => el !== box() && box()!.contains(el)

const filterBy = (value: string) =>
  fireEvent.change(within(main()).getByRole('searchbox'), {
    target: { value },
  })

test('LG.7, LG.14: at the end and never scrolled, clearing the filter brings the box back to the end (browser review)', async () => {
  await opened({ tails: [tail(many(20))] })
  const g = geometry()
  filterBy('n19')
  await waitFor(() => expect(texts()).toEqual(['n19']))
  expect(g.top).toBe(0)
  // The browser's own clamp fires a scroll event: the sizes changed with it.
  fireEvent.scroll(box()!)
  filterBy('')
  await waitFor(() => expect(texts()).toHaveLength(20))
  await waitFor(() => expect(g.top).toBe(g.end))
})

test.each([
  ['the box', isBox],
  ['the content', inBox],
])(
  'LG.24: a size change of %s reported by a ResizeObserver keeps a box that was at its end at its end (browser review)',
  async (_name, which) => {
    const resize = stubResize()
    await opened({ tails: [tail(many(20))] })
    const g = geometry()
    expect(resize.observed().filter(which), 'observed').not.toEqual([])
    g.view(60)
    g.row(30)
    expect(g.top).not.toBe(g.end)
    await resize.report(which)
    await waitFor(() => expect(g.top).toBe(g.end))
  },
)

test('LG.24: a box the reader scrolled up stays where it is on a size change (browser review)', async () => {
  const resize = stubResize()
  await opened({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(100)
  g.view(60)
  g.row(30)
  await resize.report(() => true)
  expect(g.top).toBe(100)
})

test.each([
  ['clientHeight', (g: ReturnType<typeof geometry>) => g.view(40)],
  ['scrollHeight', (g: ReturnType<typeof geometry>) => g.row(30)],
])(
  'LG.24: a scroll event that comes with a changed %s is not the reader: the box still follows (browser review)',
  async (_name, change) => {
    const { stream } = await following({ tails: [tail(many(20))] })
    const g = geometry()
    change(g)
    fireEvent.scroll(box()!)
    await push(stream, linesEvent('c2', many(2, 20)))
    await waitFor(() => expect(texts()).toHaveLength(22))
    await waitFor(() => expect(g.top).toBe(g.end))
    expect(jump()).toBeNull()
  },
)

test('LG.25: with a filter set, Jump counts only the lines the filter lets through (browser review)', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  filterBy('n')
  await waitFor(() =>
    expect(statusText()).toBe(en('logs-filter-count', '20', '20')),
  )
  const g = geometry()
  g.set(100)
  await push(
    stream,
    linesEvent('c2', [line('other'), line('n20'), line('last')]),
  )
  await waitFor(() => expect(texts()).toContain('n20'))
  await waitFor(() =>
    expect(jump()?.textContent).toContain(en('logs-jump-count', '1')),
  )
})

test('LG.25: lines the filter hides show no Jump, and are counted once it lets them through (browser review)', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  filterBy('n')
  await waitFor(() =>
    expect(statusText()).toBe(en('logs-filter-count', '20', '20')),
  )
  const g = geometry()
  g.set(100)
  await push(stream, linesEvent('c2', [line('other'), line('last')]))
  expect(jump()).toBeNull()
  filterBy('')
  await waitFor(() => expect(texts()).toContain('last'))
  await waitFor(() =>
    expect(jump()?.textContent).toContain(en('logs-jump-count', '2')),
  )
})

test('LG.25: the count is of the lines since the reader left the end, as the filter is now (brief change)', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(100)
  await push(
    stream,
    linesEvent('c2', [line('apple'), line('banana'), line('cherry')]),
  )
  const count = async (n: string) =>
    waitFor(() =>
      expect(jump()?.textContent).toContain(en('logs-jump-count', n)),
    )
  await count('3')
  // Each filter change shrinks or grows the content: the browser's clamp
  // fires a scroll event that is not the reader's.
  filterBy('apple')
  fireEvent.scroll(box()!)
  await count('1')
  filterBy('no such line')
  fireEvent.scroll(box()!)
  await waitFor(() => expect(jump()).toBeNull())
  filterBy('')
  fireEvent.scroll(box()!)
  await count('3')
})

test.each([
  ['.logs-tools > .check', '2'],
  ['.logs-tools > button', '3'],
])(
  'LG.5: the sheet puts %s in grid column %s, with the filter or without (browser review)',
  (selector, column) => {
    const sheet = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
    const columns = rulesOf(sheet)
      .filter((r) => parts(r.selector).includes(selector))
      .map((r) => declOf(r.body, 'grid-column'))
    expect(columns).toContain(column)
  },
)
