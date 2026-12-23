// fe/src/LogFollow71c.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part C (LG.21 to LG.33): Follow.
// "LG.n" is the brief's criterion n. Amended by brief 129: Follow is on at
// arrival, and what it does about a lost stream or a hidden tab is
// LogFollow129.test.tsx's. The wire is the bff's (logs.rs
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
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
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
  await waitFor(() => expect(document.querySelector('main h1')).not.toBeNull())
  await waitFor(() => expect(box()).not.toBeNull())
  return ctx
}

/** Waits for the stream that opens at arrival (129 LW129.17). */
async function following(options: Parameters<typeof opened>[0] = {}) {
  const ctx = await opened(options)
  await waitFor(() => expect(ctx.streams).toHaveLength(1))
  await act(async () => {})
  return { ...ctx, stream: ctx.streams[0]! }
}

/** Writes to a stream inside act. */
async function push(stream: Stream, ...chunks: string[]) {
  await act(async () => {
    for (const c of chunks) stream.send(c)
  })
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

// ── LG.21 The switch ────────────────────────────────────────────────────

test('LG.21: while the tail is pending the switch is aria-disabled and a press opens nothing', async () => {
  startAt('#/logs/manager')
  let answer!: (r: Response) => void
  const pending = new Promise<Response>((r) => {
    answer = r
  })
  const { asked } = wire([() => pending as unknown as Response], [])
  render(<App />)
  await waitFor(() => expect(document.querySelector('main h1')).not.toBeNull())
  const sw = await waitFor(follow)
  expect(sw.getAttribute('aria-disabled')).toBe('true')
  fireEvent.click(sw)
  expect(sw.checked).toBe(true)
  expect(asked).toEqual([])
  await act(async () => {
    answer(tail(LINES)())
  })
  await waitFor(() => expect(follow().getAttribute('aria-disabled')).toBeNull())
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
  await waitFor(() => expect(streams).toHaveLength(1))
  await push(streams[0]!, linesEvent('c2', [line('first')]))
  await waitFor(() => expect(texts()).toEqual(['first']))
  expect(box()!.textContent).not.toContain(en('logs-empty'))
  expect(within(main()).getByRole('searchbox')).toBeTruthy()
})

// ── LG.24, LG.25 The reader's place ─────────────────────────────────────

test('LG.24: a box at its end follows the new lines and shows no Jump', async () => {
  const { stream } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(g.end)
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
  expect(follow().checked).toBe(false)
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
  expect(statusText()).toBe(en('logs-follow-paused'))
  fireEvent.click(button)
  await waitFor(() => {
    expect(follow().checked).toBe(true)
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
  expect(follow().checked).toBe(true)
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
  expect(statusText()).toBe('')
})

// ── LG.27, LG.28 Refusals ───────────────────────────────────────────────

test('LG.27: 400 log-bad-cursor reads the tail again and opens once more with the new cursor, silently', async () => {
  const { asked, tailReads, streams } = await opened({
    tails: [tail(LINES, 'old'), tail([line('fresh')], 'new')],
    answers: [refuse(400, 'log-bad-cursor')],
  })
  await waitFor(() => expect(streams).toHaveLength(1))
  await waitFor(() => expect(texts()).toEqual(['fresh']))
  expect(asked.map((a) => a.cursor)).toEqual(['old', 'new'])
  expect(tailReads).toHaveLength(2)
  expect(follow().checked).toBe(true)
  expect(alertText()).toBe('')
})

test('LG.28: 403 session-not-administrator on the stream takes the removed path', async () => {
  startAt('#/logs/manager')
  wire([tail(LINES)], [refuse(403, 'session-not-administrator')])
  render(<App />)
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
  expect(statusText()).toBe('')
  fireEvent.change(within(main()).getByRole('searchbox'), {
    target: { value: 'n2002' },
  })
  await waitFor(() =>
    expect(statusText()).toBe(en('logs-filter-count', '1', '2000')),
  )
}, 30_000)

// ── LG.32, LG.33 Leaving, off ───────────────────────────────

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

// ── The review of Follow ────────────────────────────────────────────────

/** Following, scrolled up, two new lines counted and the focus on Jump. */
async function onJump() {
  const ctx = await following({ tails: [tail(many(20))] })
  const g = geometry()
  g.set(0)
  await push(ctx.streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(jump()).not.toBeNull())
  jump()!.focus()
  expect(document.activeElement).toBe(jump())
  return { ...ctx, g }
}

test('LG.24, LG.25: the box scrolled to its end by the wheel while the focus is on Jump moves the focus to the box (review)', async () => {
  const { g } = await onJump()
  await act(async () => g.set(g.end))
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
  expect(follow().checked).toBe(true)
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
  fireEvent.scroll(box()!)
  await resize.report(() => true)
  expect(g.top).toBe(100)
  expect(follow().checked).toBe(false)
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
    expect(g.top, 'back to the end with the event').toBe(g.end)
    expect(follow().checked).toBe(true)
    expect(statusText()).toBe('')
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
