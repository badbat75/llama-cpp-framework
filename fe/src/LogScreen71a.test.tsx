// fe/src/LogScreen71a.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), part A (LG.1 to LG.12): the route, the
// nav entry, the picker, the tail and how a line looks. Part B (filter,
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
  quiet,
  reply,
  startAt,
  type BffOptions,
} from './test/bff.ts'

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
const picker = () => screen.getByRole('navigation', { name: en('logs-picker') })
const mainNav = () => screen.getByRole('navigation', { name: en('nav-label') })
const pickerNames = () =>
  within(picker())
    .getAllByRole('link')
    .map((a) => a.textContent?.trim() ?? '')

/** Opens the app at `hash` and waits for the first answer of the log. */
async function open(
  hash: string,
  answers: Record<string, Answer> | Answer = ok(LINES),
  options: BffOptions = {},
) {
  startAt(hash)
  const ctx = withLogs(answers, options)
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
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

test('LG.1: #/logs alone is rewritten in place to the first instance in the nav order, with no history entry', async () => {
  const before = window.history.length
  const { logCalls } = await open('#/logs')
  await waitFor(() =>
    expect(window.location.hash).toBe(`#/logs/instance/${INSTANCES[0]!.id}`),
  )
  expect(window.history.length, 'replaced, not pushed').toBe(before)
  await waitFor(() => expect(box()).not.toBeNull())
  expect(logCalls, 'only the final log is read').toEqual([
    `/api/logs/instance/${INSTANCES[0]!.id}`,
  ])
})

test('LG.1: #/logs with no instance in the nav goes to #/logs/manager', async () => {
  const { logCalls } = await open('#/logs', ok(LINES), {
    instances: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await waitFor(() => expect(window.location.hash).toBe('#/logs/manager'))
  await waitFor(() => expect(box()).not.toBeNull())
  expect(logCalls).toEqual(['/api/logs/manager'])
})

test('LG.1: any other #/logs/... shows api-log-unknown and sends no request', async () => {
  const { bff, logCalls } = await open('#/logs/nonsense')
  expect(await within(main()).findByText(en('api-log-unknown'))).toBeTruthy()
  await quiet(bff)
  expect(logCalls).toEqual([])
  expect(box()).toBeNull()
})

// ── LG.2 Nav entry ──────────────────────────────────────────────────────

test('LG.2: Logs is the first li of the last list, right before About, linking #/logs', async () => {
  await open('#/')
  const logs = await within(mainNav()).findByRole('link', {
    name: en('nav-logs'),
  })
  const about = within(mainNav()).getByRole('link', { name: en('nav-about') })
  expect(logs.getAttribute('href')).toBe('#/logs')
  const ul = logs.closest('ul')!
  expect(about.closest('ul'), 'one list with About').toBe(ul)
  expect(ul.querySelector('li'), 'the first li').toBe(logs.closest('li'))
  const names = Array.from(ul.querySelectorAll('li')).map((li) =>
    li.textContent?.trim(),
  )
  expect(names).toEqual([en('nav-logs'), en('nav-about')])
  expect(ul.getAttribute('aria-label'), 'the list is the unlabelled one').toBe(
    null,
  )
})

test.each(['#/logs/manager', '#/logs/instance/coder', '#/logs/web'])(
  'LG.2: %s marks the Logs link aria-current="page"',
  async (hash) => {
    await open(hash)
    const logs = await within(mainNav()).findByRole('link', {
      name: en('nav-logs'),
    })
    expect(logs.getAttribute('aria-current')).toBe('page')
    expect(
      within(mainNav())
        .getByRole('link', { name: en('nav-about') })
        .getAttribute('aria-current'),
    ).toBeNull()
  },
)

test('LG.2: the Logs link is not current on another page', async () => {
  await open('#/about')
  const logs = await within(mainNav()).findByRole('link', {
    name: en('nav-logs'),
  })
  expect(logs.getAttribute('aria-current')).toBeNull()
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

test('LG.3: p.intro under the h1 says logs-intro', async () => {
  await open('#/logs/manager')
  const h1 = await within(main()).findByRole('heading', { level: 1 })
  const intro = main().querySelector('p.intro')
  expect(intro?.textContent).toBe(en('logs-intro'))
  expect(h1.compareDocumentPosition(intro!)).toBe(
    Node.DOCUMENT_POSITION_FOLLOWING,
  )
})

// ── LG.4 Picker ─────────────────────────────────────────────────────────

test('LG.4: the picker is a nav of links: the instances, Gateway, Manager, Web service, in that order', async () => {
  await open('#/logs/manager')
  await screen.findByRole('navigation', { name: en('logs-picker') })
  expect(picker().querySelectorAll('ul')).toHaveLength(1)
  expect(pickerNames()).toEqual([
    'default',
    'coder',
    en('logs-name-gateway'),
    en('logs-name-manager'),
    en('logs-name-web'),
  ])
  expect(
    within(picker())
      .getAllByRole('link')
      .map((a) => a.getAttribute('href')),
  ).toEqual([
    '#/logs/instance/default',
    '#/logs/instance/coder',
    '#/logs/gateway',
    '#/logs/manager',
    '#/logs/web',
  ])
  expect(
    screen.queryByRole('combobox'),
    'navigation, never a select',
  ).toBeNull()
  const intro = main().querySelector('p.intro')!
  expect(
    intro.compareDocumentPosition(picker()) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after the intro',
  ).toBeTruthy()
})

test('LG.4: the current log has aria-current="page", the others none', async () => {
  await open('#/logs/instance/coder')
  await screen.findByRole('navigation', { name: en('logs-picker') })
  const current = within(picker())
    .getAllByRole('link')
    .filter((a) => a.getAttribute('aria-current') === 'page')
  expect(current.map((a) => a.textContent)).toEqual(['coder'])
})

test('LG.4: Gateway is left out when the node has no gateway', async () => {
  await open('#/logs/manager', ok(LINES), {
    navGateway: () =>
      reply(200, { installed: false, enabled: false, state: 'inactive' }),
  })
  await screen.findByRole('navigation', { name: en('logs-picker') })
  await waitFor(() =>
    expect(pickerNames()).toEqual([
      'default',
      'coder',
      en('logs-name-manager'),
      en('logs-name-web'),
    ]),
  )
})

test('LG.4: with the instance list failed, only the three framework links show', async () => {
  await open('#/logs/manager', ok(LINES), {
    instances: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await screen.findByRole('navigation', { name: en('logs-picker') })
  await waitFor(() =>
    expect(pickerNames()).toEqual([
      en('logs-name-gateway'),
      en('logs-name-manager'),
      en('logs-name-web'),
    ]),
  )
})

test('LG.4: an instance name too long for the pill keeps its whole text in the title', async () => {
  const long =
    'a-very-long-instance-label-that-the-pill-must-cut-with-an-ellipsis'
  await open('#/logs/manager', ok(LINES), {
    instances: [
      { id: 'ab12cd34', engine: 'llama.cpp', state: 'active', label: long },
    ],
  })
  const link = await within(
    await screen.findByRole('navigation', { name: en('logs-picker') }),
  ).findByRole('link', { name: long })
  expect(link.getAttribute('title')).toBe(long)
})

test('LG.4: choosing another log is navigation: the hash changes and the new log is read', async () => {
  const { logCalls } = await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  fireEvent.click(
    within(picker()).getByRole('link', { name: en('logs-name-web') }),
  )
  await within(main()).findByRole('heading', {
    level: 1,
    name: en('logs-title', en('logs-name-web')),
  })
  expect(logCalls).toEqual(['/api/logs/manager', '/api/logs/web'])
})

// ── LG.5 Toolbar and status lines ───────────────────────────────────────

test('LG.5: div.logs-tools, then p.logs-status (role status) and p.logs-alert (role alert), empty, always in the DOM', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  const tools = main().querySelector('div.logs-tools')!
  const status = main().querySelector('p.logs-status')!
  const alert = main().querySelector('p.logs-alert')!
  expect(tools).not.toBeNull()
  expect(status.getAttribute('role')).toBe('status')
  expect(alert.getAttribute('role')).toBe('alert')
  expect(status.textContent).toBe('')
  expect(alert.textContent).toBe('')
  const after = (a: Element, b: Element) =>
    a.compareDocumentPosition(b) & Node.DOCUMENT_POSITION_FOLLOWING
  expect(after(picker(), tools), 'toolbar after the picker').toBeTruthy()
  expect(after(tools, status), 'status after the toolbar').toBeTruthy()
  expect(after(status, alert), 'alert after the status').toBeTruthy()
  expect(after(alert, box()!), 'box after the alerts').toBeTruthy()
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

test('LG.6: each picker change reads the tail again, with the loading status', async () => {
  const web = held()
  await open('#/logs/manager', { manager: ok(LINES), web: web.answer })
  await waitFor(() => expect(box()).not.toBeNull())
  fireEvent.click(
    within(picker()).getByRole('link', { name: en('logs-name-web') }),
  )
  expect(await screen.findByText(en('logs-loading'))).toBeTruthy()
  expect(box(), 'the old lines are not shown for the new log').toBeNull()
  await act(async () => {
    web.resolve(reply(200, tail([{ time: null, text: 'a web line' }])))
  })
  expect(await within(main()).findByText('a web line')).toBeTruthy()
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

test('LG.11: 404 log-unknown shows api-log-unknown alone: no box, no Read again, the picker stays', async () => {
  await open('#/logs/manager', () =>
    reply(404, { key: 'log-unknown', args: [] }),
  )
  expect(await within(main()).findByText(en('api-log-unknown'))).toBeTruthy()
  expect(readAgain()).toBeNull()
  expect(box()).toBeNull()
  expect(main().querySelector('div.logs-tools, p.logs-status')).toBeNull()
  expect(picker()).toBeTruthy()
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
  expect(picker()).toBeTruthy()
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
  expect(picker()).toBeTruthy()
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
      name: en('instance-show-log'),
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

test('LG.12: following the instance page link opens that instance log', async () => {
  const { logCalls } = await open('#/instances/coder')
  fireEvent.click(
    await within(main()).findByRole('link', { name: en('instance-show-log') }),
  )
  await within(main()).findByRole('heading', {
    level: 1,
    name: en('logs-title', 'coder'),
  })
  expect(logCalls).toEqual(['/api/logs/instance/coder'])
})

// ── LG.4 classes, stale answers, focus ──────────────────────────────────

test('LG.4: the picker nav carries logs-picker and every link in it logs-pick (the classes index.css styles)', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  expect(picker().classList.contains('logs-picker')).toBe(true)
  const links = within(picker()).getAllByRole('link')
  expect(links.length).toBeGreaterThan(2)
  for (const a of links)
    expect(a.classList.contains('logs-pick'), a.textContent ?? '').toBe(true)
})

test('LG.6: a stale answer is dropped: the manager read answers after the web one and the web lines stay', async () => {
  const h = held()
  await open('#/logs/manager', {
    manager: h.answer,
    web: ok([{ time: null, text: 'web line only' }]),
  })
  await screen.findByText(en('logs-loading'))
  await screen.findByRole('navigation', { name: en('logs-picker') })
  fireEvent.click(
    within(picker()).getByRole('link', { name: en('logs-name-web') }),
  )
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
  await screen.findByRole('navigation', { name: en('logs-picker') })
  fireEvent.click(
    within(picker()).getByRole('link', { name: en('logs-name-web') }),
  )
  expect(await within(main()).findByText('web line only')).toBeTruthy()
  await act(async () => {
    h.resolve(reply(200, tail([{ time: null, text: 'late manager line' }])))
  })
  await act(async () => {})
  expect(within(main()).queryByText('late manager line')).toBeNull()
  expect(within(main()).getByText('web line only')).toBeTruthy()
})

test('LG.7: focus stays on the h1 after a picker change and its answer', async () => {
  await open('#/logs/manager')
  await waitFor(() => expect(box()).not.toBeNull())
  fireEvent.click(
    within(picker()).getByRole('link', { name: en('logs-name-web') }),
  )
  const h1 = await within(main()).findByRole('heading', {
    level: 1,
    name: en('logs-title', en('logs-name-web')),
  })
  await waitFor(() => expect(box()).not.toBeNull())
  await act(async () => {})
  expect(document.activeElement).toBe(h1)
})
