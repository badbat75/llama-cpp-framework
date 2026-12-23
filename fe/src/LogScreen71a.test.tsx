// fe/src/LogScreen71a.test.tsx
// Amended by brief 129 (LogWindow129.test.tsx): the nav entry, the picker and
// the bare route's rewrite to a log are gone.
// Brief 71 (fe/briefs/71-log-screen.md), part A (LG.1 to LG.12): the route, the
// tail and how a line looks. Part B (filter,
// Download) and part C (Follow) are other files. "LG.n" is the brief's
// criterion n. The log routes have no option in the shared fake bff, so
// `withLogs` answers `/api/logs/...` and hands every other path to the fake.
// Not pinned here (jsdom draws no boxes): the look of LG.4, LG.7, LG.8 and
// LG.9 (CSS), the box scrolled to its end after the answer (LG.7), the focus
// ring and the layout of sections 7 and 8; those belong to the UX check. The
// disabled Follow and Download of LG.6 belong to parts C and B, which add them.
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
  INSTANCES,
  arrived,
  en,
  fakeBff,
  held,
  instanceName,
  navigate,
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'
import { fakeStream } from './test/stream.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

type Line = { time: string | null; text: string }
type Answer = Response | ((init?: RequestInit) => Response | Promise<Response>)

/** The tail's 200 body (brief 71 section 0). */
const tail = (lines: Line[], truncated = false) => ({
  lines,
  cursor: lines.length === 0 ? null : 'c1',
  truncated,
})

const ok =
  (lines: Line[], truncated = false) =>
  () =>
    reply(200, tail(lines, truncated))

const LINES: Line[] = [
  { time: '2026-12-11T09:30:01Z', text: 'first line of the log' },
  { time: '2026-12-11T09:30:03Z', text: 'second line of the log' },
]

/**
 * The app signed in, the log routes answered by `answers` (the path after
 * `/api/logs/`, or `*`), every other path by the fake bff. Returns the paths
 * the log routes were asked for, in order.
 */
function withLogs(
  answers: Record<string, Answer> | Answer,
  options: BffOptions = {},
) {
  const bff = fakeBff(options)
  const logCalls: string[] = []
  const inner = bff.fetch
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      // Follow is on at arrival (129 LW129.17): the stream opens and stays
      // quiet, and is not one of the reads these tests count.
      if (path.endsWith('/stream'))
        return Promise.resolve(fakeStream().respond(init))
      logCalls.push(path)
      const rest = path.slice('/api/logs/'.length)
      const a =
        typeof answers === 'function' || answers instanceof Response
          ? answers
          : (answers[rest] ?? answers['*'])
      if (a === undefined)
        return Promise.reject(new TypeError(`unexpected GET ${path}`))
      return Promise.resolve(typeof a === 'function' ? a(init) : a.clone())
    }),
  )
  return { bff, logCalls }
}

const main = () => screen.getByRole('main')
/** Opens the app at `hash` and waits for the first answer of the log. */
async function open(
  hash: string,
  answers: Record<string, Answer> | Answer = ok(LINES),
  options: BffOptions = {},
) {
  startAt(hash)
  const ctx = withLogs(answers, options)
  render(<App />)
  await waitFor(() => expect(document.querySelector('main h1')).not.toBeNull())
  return ctx
}

const box = () => document.querySelector<HTMLElement>('.logs-box')

/** The local time the brief's formula gives (LG.8). */
const localTime = (utc: string) =>
  new Date(utc).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  })
const localDay = (utc: string) =>
  new Date(utc).toLocaleDateString(undefined, { dateStyle: 'full' })

// ── LG.1 Route ──────────────────────────────────────────────────────────

test.each([
  ['#/logs/manager', '/api/logs/manager'],
  ['#/logs/web', '/api/logs/web'],
  ['#/logs/gateway', '/api/logs/gateway'],
  ['#/logs/instance/coder', '/api/logs/instance/coder'],
])('LG.1: %s reads the tail at %s, once', async (hash, path) => {
  const { logCalls } = await open(hash)
  await waitFor(() => expect(box()).not.toBeNull())
  expect(logCalls).toEqual([path])
})

test('LG.1: any other #/logs/... shows api-log-unknown and sends no request', async () => {
  const { bff, logCalls } = await open('#/logs/nonsense')
  expect(await within(main()).findByText(en('api-log-unknown'))).toBeTruthy()
  await quiet(bff)
  expect(logCalls).toEqual([])
  expect(box()).toBeNull()
})

// ── LG.3 Heading and title ──────────────────────────────────────────────

test.each([
  ['#/logs/manager', en('logs-name-manager')],
  ['#/logs/web', en('logs-name-web')],
  ['#/logs/gateway', en('logs-name-gateway')],
  ['#/logs/instance/coder', 'coder'],
])(
  'LG.3: %s: the h1 is "<name> log", focused, and the document title follows',
  async (hash, name) => {
    await open(hash)
    const title = en('logs-title', name)
    const h1 = await within(main()).findByRole('heading', {
      level: 1,
      name: title,
    })
    expect(h1.getAttribute('tabindex')).toBe('-1')
    await arrived(h1, `${title} | Private AI Framework`)
  },
)

test('LG.3: an instance without a label is named <engine> :<port>', async () => {
  const unlabelled = {
    id: 'ab12cd34',
    engine: 'llama.cpp',
    state: 'active',
    port: 8081,
  }
  await open('#/logs/instance/ab12cd34', ok(LINES), {
    instances: [unlabelled],
  })
  expect(
    await within(main()).findByRole('heading', {
      level: 1,
      name: en('logs-title', instanceName(unlabelled)),
    }),
  ).toBeTruthy()
})

test('LG.3: an id the nav list does not hold is named "Instance"; the route still asks the bff', async () => {
  const { logCalls } = await open('#/logs/instance/zz99zz99', () =>
    reply(404, { key: 'log-unknown', args: [] }),
  )
  expect(
    await within(main()).findByRole('heading', {
      level: 1,
      name: en('logs-title', en('logs-name-instance-unknown')),
    }),
  ).toBeTruthy()
  expect(logCalls).toEqual(['/api/logs/instance/zz99zz99'])
})

// ── LG.6 Loading ────────────────────────────────────────────────────────

test('LG.6: while the tail is pending a role="status" says logs-loading; no box; a skeleton only after 300 ms', async () => {
  // The clock is fully fake: a real-time advance could pass the 300 ms of
  // the skeleton before the "not yet" check on a loaded machine.
  vi.useFakeTimers()
  const h = held()
  startAt('#/logs/manager')
  withLogs(h.answer, {})
  render(<App />)
  for (let i = 0; i < 30; i++) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1)
    })
  }
  const status = screen.getByText(en('logs-loading'))
  expect(status.closest('[role="status"]')).not.toBeNull()
  expect(box()).toBeNull()
  expect(document.querySelector('.logs-skeleton'), 'not yet').toBeNull()
  await act(async () => {
    await vi.advanceTimersByTimeAsync(310)
  })
  expect(
    document.querySelector('.logs-skeleton'),
    'after 300 ms',
  ).not.toBeNull()
  await act(async () => {
    h.resolve(reply(200, tail(LINES)))
  })
  for (let i = 0; i < 30 && box() === null; i++) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(1)
    })
  }
  expect(box()).not.toBeNull()
  expect(document.querySelector('.logs-skeleton')).toBeNull()
})

// ── LG.7 The box ────────────────────────────────────────────────────────

test('LG.7: the box is a focusable region named "Lines of the <name> log"', async () => {
  await open('#/logs/instance/coder')
  const region = await within(main()).findByRole('region', {
    name: en('logs-lines', 'coder'),
  })
  expect(region.matches('div.logs-box')).toBe(true)
  expect(region.getAttribute('tabindex')).toBe('0')
})

test('LG.7: focus stays on the h1 after the answer', async () => {
  await open('#/logs/manager')
  const h1 = await within(main()).findByRole('heading', { level: 1 })
  await waitFor(() => expect(box()).not.toBeNull())
  expect(document.activeElement).toBe(h1)
})

// ── LG.8 A line ─────────────────────────────────────────────────────────

test('LG.8: one div.log-line per line, oldest first, a time element then the text', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  const rows = Array.from(box()!.querySelectorAll('.log-line'))
  expect(rows).toHaveLength(2)
  expect(rows.map((r) => r.lastElementChild?.textContent)).toEqual([
    'first line of the log',
    'second line of the log',
  ])
  expect(rows[0]!.lastElementChild!.tagName).toBe('SPAN')
  const time = rows[0]!.firstElementChild!
  expect(time.tagName).toBe('TIME')
  expect(time.getAttribute('datetime')).toBe(LINES[0]!.time)
  expect(time.textContent).toBe(localTime(LINES[0]!.time!))
  expect(time.textContent, 'HH:MM:SS, 24 h').toMatch(/^\d\d:\d\d:\d\d$/)
})

test('LG.8: a line with time null keeps its time cell empty, with no time element', async () => {
  await open('#/logs/manager', ok([{ time: null, text: 'no time here' }]))
  await waitFor(() => expect(box()).not.toBeNull())
  const row = box()!.querySelector('.log-line')!
  expect(row.querySelector('time')).toBeNull()
  expect(row.children).toHaveLength(2)
  expect(row.children[0]!.textContent).toBe('')
  expect(row.children[1]!.textContent).toBe('no time here')
})

test('LG.8: a line is text, never markup', async () => {
  await open(
    '#/logs/manager',
    ok([{ time: null, text: '<b>bold</b> & <script>x</script>' }]),
  )
  await waitFor(() => expect(box()).not.toBeNull())
  expect(box()!.querySelector('b, script')).toBeNull()
  expect(box()!.querySelector('.log-line')!.lastElementChild!.textContent).toBe(
    '<b>bold</b> & <script>x</script>',
  )
})

// ── LG.9 Date rows ──────────────────────────────────────────────────────

test('LG.9: one date row before the first timed line, none between lines of the same day', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  const days = box()!.querySelectorAll('.log-day')
  expect(days).toHaveLength(1)
  expect(days[0]!.textContent).toBe(localDay(LINES[0]!.time!))
  const first = box()!.querySelector('.log-line')!
  expect(
    days[0]!.compareDocumentPosition(first) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

/** The one wrapper around the rows: the box's only child when no note
 * shows, so no row sits outside it. */
function rowsWrapper(): Element {
  expect(box()!.children).toHaveLength(1)
  return box()!.firstElementChild!
}

test('LG.9: a line on another local date gets a date row before it', async () => {
  const lines = [
    { time: '2026-12-09T12:00:00Z', text: 'old one' },
    { time: '2026-12-11T12:00:00Z', text: 'new one' },
  ]
  await open('#/logs/manager', ok(lines))
  await waitFor(() => expect(box()).not.toBeNull())
  const kids = Array.from(rowsWrapper().children).map((el) =>
    el.classList.contains('log-day')
      ? `day:${el.textContent}`
      : el.classList.contains('log-line')
        ? `line:${el.lastElementChild?.textContent}`
        : 'other',
  )
  expect(kids.filter((k) => k !== 'other')).toEqual([
    `day:${localDay(lines[0]!.time)}`,
    'line:old one',
    `day:${localDay(lines[1]!.time)}`,
    'line:new one',
  ])
})

test('LG.9: a null time never starts a date row', async () => {
  await open(
    '#/logs/manager',
    ok([
      { time: null, text: 'untimed first' },
      { time: '2026-12-11T09:30:01Z', text: 'timed' },
      { time: null, text: 'untimed last' },
    ]),
  )
  await waitFor(() => expect(box()).not.toBeNull())
  const kids = Array.from(rowsWrapper().children).map((el) =>
    el.classList.contains('log-day') ? 'day' : 'line',
  )
  expect(kids).toEqual(['line', 'day', 'line', 'line'])
})

// ── LG.10 Notes and the empty log ───────────────────────────────────────

test('LG.10: truncated true puts p.logs-note logs-truncated first in the box, before the lines', async () => {
  await open('#/logs/manager', ok(LINES, true))
  await waitFor(() => expect(box()).not.toBeNull())
  const note = box()!.querySelector('p.logs-note')!
  expect(note.textContent).toBe(en('logs-truncated'))
  expect(box()!.firstElementChild).toBe(note)
})

test('LG.10: truncated false shows no note', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  expect(box()!.querySelector('p.logs-note')).toBeNull()
})

test('LG.10: an empty log shows only logs-empty in the box', async () => {
  await open('#/logs/manager', ok([]))
  await waitFor(() => expect(box()).not.toBeNull())
  expect(box()!.textContent).toBe(en('logs-empty'))
  expect(box()!.querySelector('.log-line, .log-day')).toBeNull()
})

// ── LG.11 Errors of the tail ────────────────────────────────────────────

const readAgain = () =>
  within(main()).queryByRole('button', { name: en('read-again') })

test('LG.11: 404 log-unknown shows api-log-unknown alone: no box, no Read again', async () => {
  await open('#/logs/manager', () =>
    reply(404, { key: 'log-unknown', args: [] }),
  )
  expect(await within(main()).findByText(en('api-log-unknown'))).toBeTruthy()
  expect(readAgain()).toBeNull()
  expect(box()).toBeNull()
})

test('LG.11: 503 log-unavailable shows api-log-unavailable and Read again', async () => {
  await open('#/logs/manager', () =>
    reply(503, { key: 'log-unavailable', args: [] }),
  )
  expect(
    await within(main()).findByText(en('api-log-unavailable')),
  ).toBeTruthy()
  expect(readAgain()).not.toBeNull()
  expect(box()).toBeNull()
})

test.each<[string, Answer]>([
  ['502 client-other', () => reply(502, { key: 'client-other', args: [] })],
  ['500 with an unknown key', () => reply(500, { key: 'surprise', args: [] })],
  ['500 with no JSON', () => reply(500, 'a detail')],
  ['a 200 that is not JSON', () => reply(200, 'not json')],
  ['a 200 with no lines array', () => reply(200, { cursor: null })],
  ['a network failure', () => Promise.reject(new TypeError('failed to fetch'))],
])('LG.11: %s shows logs-failed and Read again', async (_name, answer) => {
  await open('#/logs/manager', answer)
  expect(await within(main()).findByText(en('logs-failed'))).toBeTruthy()
  expect(readAgain()).not.toBeNull()
  expect(box()).toBeNull()
})

test('LG.11: a read pending past 15 s shows logs-failed and Read again', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const h = held()
  await open('#/logs/manager', h.answer)
  await screen.findByText(en('logs-loading'))
  await act(async () => {
    await vi.advanceTimersByTimeAsync(15_100)
  })
  expect(await within(main()).findByText(en('logs-failed'))).toBeTruthy()
  expect(readAgain()).not.toBeNull()
})

test('LG.11: Read again reads the tail again, back to the loading state, and the lines show', async () => {
  let n = 0
  const { logCalls } = await open('#/logs/manager', () =>
    ++n === 1
      ? reply(503, { key: 'log-unavailable', args: [] })
      : reply(200, tail(LINES)),
  )
  fireEvent.click(
    await within(main()).findByRole('button', { name: en('read-again') }),
  )
  expect(await within(main()).findByText('first line of the log')).toBeTruthy()
  expect(logCalls).toEqual(['/api/logs/manager', '/api/logs/manager'])
  expect(within(main()).queryByText(en('api-log-unavailable'))).toBeNull()
})

test('LG.11: a Message after Read again is role="alert"; at arrival it is a plain paragraph', async () => {
  await open('#/logs/manager', () =>
    reply(503, { key: 'log-unavailable', args: [] }),
  )
  const arrival = await within(main()).findByText(en('api-log-unavailable'))
  expect(arrival.closest('[role="alert"]'), 'plain at arrival').toBeNull()
  fireEvent.click(
    await within(main()).findByRole('button', { name: en('read-again') }),
  )
  await waitFor(() =>
    expect(
      within(main())
        .getByText(en('api-log-unavailable'))
        .closest('[role="alert"]'),
    ).not.toBeNull(),
  )
})

test('LG.11: 401 session-required shows the sign-in in place', async () => {
  await open('#/logs/manager', () =>
    reply(401, { key: 'session-required', args: [] }),
  )
  expect(
    await within(main()).findByRole('button', { name: en('signin-submit') }),
  ).toBeTruthy()
})

test('LG.11: 403 session-not-administrator takes the removed-from-the-group path', async () => {
  await open('#/logs/manager', () =>
    reply(403, { key: 'session-not-administrator', args: [] }),
  )
  expect(await within(main()).findByText(en('session-revoked'))).toBeTruthy()
})

// ── LG.12 Instance page link ────────────────────────────────────────────

test.each(['active', 'inactive', 'failed'])(
  'LG.12: the instance page, state %s, has a "Show log" link to #/logs/instance/<id> before the run actions (120 FU120.6)',
  async (state) => {
    await open('#/instances/coder', ok(LINES), {
      instances: [{ ...INSTANCES[1]!, state }],
    })
    const link = await within(main()).findByRole('link', {
      name: `${en('instance-show-log')} ${en('logs-opens-window')}`,
    })
    expect(link.getAttribute('href')).toBe('#/logs/instance/coder')
    expect(link.querySelector('svg'), 'the scroll-text icon').not.toBeNull()
    const start = within(main()).getByRole('button', { name: en('run-start') })
    expect(
      start.compareDocumentPosition(link) & Node.DOCUMENT_POSITION_PRECEDING,
      'before the run actions',
    ).toBeTruthy()
  },
)

// ── LG.4 classes, stale answers, focus ──────────────────────────────────

test('LG.6: a stale answer is dropped: the manager read answers after the web one and the web lines stay', async () => {
  const h = held()
  await open('#/logs/manager', {
    manager: h.answer,
    web: ok([{ time: null, text: 'web line only' }]),
  })
  await screen.findByText(en('logs-loading'))
  navigate('#/logs/web')
  expect(await within(main()).findByText('web line only')).toBeTruthy()
  await act(async () => {
    h.resolve(reply(200, tail([{ time: null, text: 'late manager line' }])))
  })
  await act(async () => {})
  expect(within(main()).queryByText('late manager line')).toBeNull()
  expect(within(main()).getByText('web line only')).toBeTruthy()
})

test('LG.11: a Read again overtaken by a log change: its late answer does not show', async () => {
  const h = held()
  let n = 0
  await open('#/logs/manager', {
    manager: (init) =>
      ++n === 1
        ? reply(503, { key: 'log-unavailable', args: [] })
        : h.answer(init),
    web: ok([{ time: null, text: 'web line only' }]),
  })
  fireEvent.click(
    await within(main()).findByRole('button', { name: en('read-again') }),
  )
  await screen.findByText(en('logs-loading'))
  navigate('#/logs/web')
  expect(await within(main()).findByText('web line only')).toBeTruthy()
  await act(async () => {
    h.resolve(reply(200, tail([{ time: null, text: 'late manager line' }])))
  })
  await act(async () => {})
  expect(within(main()).queryByText('late manager line')).toBeNull()
  expect(within(main()).getByText('web line only')).toBeTruthy()
})
