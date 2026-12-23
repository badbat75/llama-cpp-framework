import { readFileSync } from 'node:fs'
import { join } from 'node:path'
// fe/briefs/129-log-window.md, slice W2 (LW129.17 to .32): Follow in the log
// window. "LW129.n" is the brief's criterion n. .18 is brief 71's LG.24 and
// LG.25 (LogFollow71c.test.tsx, now with Follow on at arrival), and so is Off
// closing the stream of .30 (LG.33); a closed window's fetch is the
// browser's to end. The 403 of .26 is LG.28's there.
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
import { en, held, startAt, stubDialog } from './test/bff.ts'
import {
  GAP_EVENT,
  HEARTBEAT,
  linesEvent,
  RESTARTED_EVENT,
  fakeStream,
} from './test/stream.ts'
import {
  alertText,
  box,
  filterField,
  follow,
  geometry,
  line,
  main,
  many,
  offline,
  push,
  refuse,
  showTab,
  signIn,
  status,
  strip,
  tail,
  texts,
  type,
  wire,
  type Answer,
} from './test/logWindow.ts'

// jsdom has no dialog methods: the sign-in dialog of .29 needs them.
let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  startAt('#/')
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  dialogs.restore()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(document, 'hidden')
  startAt('')
})

/** A turn of the real event loop, taken before any clock is faked: the
 * stream's reads go on with no timer of the page's advanced. */
const realTurn = globalThis.setImmediate
async function flush() {
  for (let i = 0; i < 20; i++)
    await act(async () => {
      await new Promise((r) => realTurn(r))
    })
}

async function tick(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await flush()
}

async function opened(w: Parameters<typeof wire>[0] = {}) {
  startAt('#/logs/manager')
  const ctx = wire(w)
  render(<App />)
  await waitFor(() => expect(box()).not.toBeNull())
  return ctx
}

/** The window with its first stream asked. */
async function following(w: Parameters<typeof wire>[0] = {}) {
  const ctx = await opened(w)
  await waitFor(() => expect(ctx.asked.length).toBeGreaterThan(0))
  await flush()
  return ctx
}

/** The same with the clock faked from before the render, so every timer the
 * page sets, the stream's watchdog among them, is the test's. */
async function followingFake(w: Parameters<typeof wire>[0] = {}) {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  vi.setSystemTime(new Date('2026-12-23T10:00:00Z'))
  startAt('#/logs/manager')
  const ctx = wire(w)
  render(<App />)
  await flush()
  await flush()
  expect(box(), 'the tail is on screen').not.toBeNull()
  expect(ctx.asked, 'the stream is asked at arrival').not.toHaveLength(0)
  return ctx
}

const clock = (d: Date) =>
  d.toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    hourCycle: 'h23',
  })

/** A stream the test holds, as an answer. */
function held1() {
  const stream = fakeStream()
  const answer: Answer = (init) => stream.respond(init)
  return { stream, answer }
}

// ── .17 On at arrival ───────────────────────────────────────────────────

test('LW129.17: the switch is On from the first paint, before the tail answers; then the stream opens with its cursor, unannounced', async () => {
  const h = held()
  startAt('#/logs/manager')
  const { asked } = wire({ tails: [h.answer] })
  render(<App />)
  const sw = await waitFor(follow)
  expect(sw.checked).toBe(true)
  expect(sw.getAttribute('aria-disabled')).toBe('true')
  expect(asked).toEqual([])
  await act(async () => {
    h.resolve(tail()() as Response)
  })
  await waitFor(() => expect(asked.map((a) => a.cursor)).toEqual(['c1']))
  await flush()
  expect(status()).toBe('')
  expect(strip()).toBe('')
})

test('LW129.17: an empty log is followed too', async () => {
  const { streams, asked } = await following({ tails: [tail([], null)] })
  expect(asked.map((a) => a.cursor)).toEqual([null])
  await push(streams[0]!, linesEvent('c2', [line('first')]))
  await waitFor(() => expect(texts()).toEqual(['first']))
})

// ── .18 Scrolling up turns Follow off ───────────────────────────────────

const jump = () =>
  within(main()).queryByRole('button', {
    name: new RegExp(`^${en('logs-jump')}`),
  })

/** Following twenty lines, at the end. */
async function followed(w: Parameters<typeof wire>[0] = {}) {
  const ctx = await following({ tails: [tail(many(20))], ...w })
  return { ...ctx, g: geometry() }
}

/** The same, then scrolled up well away from the end. */
async function scrolledUp(w: Parameters<typeof wire>[0] = {}) {
  const ctx = await followed(w)
  await act(async () => ctx.g.set(100))
  return ctx
}

const isOff = () => {
  expect(follow().checked, 'the switch').toBe(false)
  expect(within(main()).getByText(en('logs-follow-off'))).toBeTruthy()
}

test('LW129.18a: a scroll of 10 px up turns Follow off at once and the view stays; the stream goes on and the new lines are counted', async () => {
  const { g, streams, asked } = await followed()
  const up = g.end - 10
  await act(async () => g.set(up))
  isOff()
  expect(status()).toBe(en('logs-follow-paused'))
  expect(g.top).toBe(up)
  expect(jump(), 'nothing new yet').toBeNull()
  await push(streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(texts()).toHaveLength(22))
  expect(g.top, 'the view stays').toBe(up)
  expect(jump()!.textContent).toContain(en('logs-jump-count', '2'))
  expect(streams[0]!.closed).toBe(false)
  expect(asked).toHaveLength(1)
})

test('LW129.18a: 1 px from the end is still the end, 2 px is not', async () => {
  const { g } = await followed()
  await act(async () => g.set(g.end - 1))
  expect(follow().checked).toBe(true)
  await act(async () => g.set(g.end - 2))
  isOff()
})

test('LW129.18a: lines that come before the scroll event of a scroll up find Follow off and leave the view', async () => {
  const { g, streams } = await followed()
  const up = g.end - 10
  box()!.scrollTop = up
  await push(streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(texts()).toHaveLength(22))
  expect(g.top).toBe(up)
  isOff()
})

test('LW129.18b: lines that come after a resize with no scroll event yet keep Follow on and the box at its end', async () => {
  const { g, streams } = await followed()
  g.view(60)
  expect(g.top).not.toBe(g.end)
  await push(streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(texts()).toHaveLength(22))
  expect(follow().checked).toBe(true)
  expect(g.top).toBe(g.end)
})

test('LW129.18b: a scroll of the reader moves nothing by the page, at the end or away from it', async () => {
  const { g } = await followed()
  const before = g.writes
  await act(async () => g.set(g.end))
  await act(async () => g.set(200))
  await act(async () => g.set(100))
  await act(async () => g.set(150))
  expect(g.writes - before).toBe(0)
})

test('LW129.18c: a scroll towards the end that stops 24 px from it turns Follow on and puts the box at its end; 25 px does not', async () => {
  const { g, asked } = await scrolledUp()
  await act(async () => g.set(g.end - 25))
  isOff()
  await act(async () => g.set(g.end - 24))
  await waitFor(() => expect(follow().checked).toBe(true))
  expect(g.top).toBe(g.end)
  expect(status()).toBe(en('logs-follow-started'))
  expect(asked).toHaveLength(1)
})

test('LW129.18c: a scroll away from the end never turns Follow on, within 24 px of it too', async () => {
  const { g } = await followed()
  await act(async () => g.set(g.end - 10))
  await act(async () => g.set(g.end - 20))
  isOff()
  expect(g.top).toBe(g.end - 20)
})

/** Off by scrolling 10 px or 20 px from the end, under a filter; then the box
 * changes size and a line the filter hides arrives, so the page has the new
 * sizes before the scroll event of the browser's scroll anchoring. */
async function anchored(fromEnd: number, view: number) {
  const ctx = await followed()
  type('n')
  await act(async () => ctx.g.set(ctx.g.end - fromEnd))
  isOff()
  ctx.g.view(view)
  await push(ctx.streams[0]!, linesEvent('c2', [line('xyz')]))
  await flush()
  return ctx
}

test('LW129.18c: a scroll event that moves the box down without bringing it nearer the end leaves Follow off; a real scroll down then turns it on (D3)', async () => {
  const { g } = await anchored(10, 90)
  const up = g.top + 4
  await act(async () => g.set(up))
  isOff()
  expect(g.top).toBe(up)
  expect(texts()).toHaveLength(20)
  await act(async () => g.set(g.end - 5))
  await waitFor(() => expect(follow().checked).toBe(true))
  expect(g.top).toBe(g.end)
})

test.each([
  ['unchanged', 0],
  ['smaller', -2],
])(
  'LW129.18c: the end coming nearer with scrollTop %s leaves Follow off (D3)',
  async (_name, step) => {
    const { g } = await anchored(20, 110)
    const at = g.top + step
    await act(async () => g.set(at))
    isOff()
    expect(g.top).toBe(at)
  },
)

test('LW129.18d: off by scrolling, the switch takes the box to the end in the same commit: no new request, no count, the focus and the filter stay', async () => {
  const { g, streams, asked } = await scrolledUp()
  type('n')
  await push(streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(jump()).not.toBeNull())
  isOff()
  follow().focus()
  fireEvent.click(follow())
  expect(follow().checked).toBe(true)
  expect(g.top).toBe(g.end)
  expect(jump()).toBeNull()
  expect(status()).toBe(en('logs-follow-started'))
  expect(document.activeElement).toBe(follow())
  expect((filterField() as HTMLInputElement).value).toBe('n')
  await flush()
  expect(asked).toHaveLength(1)
  expect(streams[0]!.closed).toBe(false)
})

test('LW129.18d: off by the switch then scrolled up, the switch goes to the end at once, then the stream opens with the held cursor', async () => {
  const again = held()
  const next = fakeStream()
  const first = held1()
  const { asked } = await following({
    tails: [tail(many(20))],
    streams: [first.answer, again.answer],
  })
  const g = geometry()
  await push(first.stream, linesEvent('c2', many(1, 20)))
  fireEvent.click(follow())
  await flush()
  await act(async () => g.set(100))
  follow().focus()
  fireEvent.click(follow())
  expect(g.top, 'before the stream answers').toBe(g.end)
  expect(asked.map((a) => a.cursor)).toEqual(['c1', 'c2'])
  expect(status(), 'said once the stream opens').not.toBe(
    en('logs-follow-started'),
  )
  await act(async () => {
    again.resolve(next.respond())
  })
  await waitFor(() => expect(status()).toBe(en('logs-follow-started')))
  await push(next, linesEvent('c3', many(2, 21)))
  await waitFor(() => expect(texts()).toHaveLength(23))
  expect(g.top).toBe(g.end)
  expect(document.activeElement).toBe(follow())
})

test('LW129.18e: Jump to newest turns Follow on, goes to the end and gives the focus to the box', async () => {
  const { g, streams, asked } = await scrolledUp()
  await push(streams[0]!, linesEvent('c2', many(2, 20)))
  await waitFor(() => expect(jump()).not.toBeNull())
  isOff()
  jump()!.focus()
  fireEvent.click(jump()!)
  expect(follow().checked).toBe(true)
  expect(g.top).toBe(g.end)
  expect(jump()).toBeNull()
  expect(document.activeElement).toBe(box())
  expect(status()).toBe(en('logs-follow-started'))
  await flush()
  expect(asked).toHaveLength(1)
})

test('LW129.18f: off by the switch, scrolling up and back to the end changes nothing', async () => {
  const { g, asked } = await followed()
  fireEvent.click(follow())
  await act(async () => g.set(100))
  expect(status()).toBe(en('logs-follow-stopped'))
  await act(async () => g.set(g.end))
  await flush()
  isOff()
  expect(status()).toBe(en('logs-follow-stopped'))
  expect(asked).toHaveLength(1)
})

test('LW129.18g: the status is written when the switch changes, not at each scroll', async () => {
  const { g } = await followed()
  await act(async () => g.set(250))
  expect(status()).toBe(en('logs-follow-paused'))
  type('n')
  const count = status()
  expect(count).not.toBe(en('logs-follow-paused'))
  await act(async () => g.set(200))
  await act(async () => g.set(100))
  expect(status()).toBe(count)
})

// ── .19 Hidden ──────────────────────────────────────────────────────────

test('LW129.19: hidden, with no animation frame and no timer, the stream stays and new lines are appended at the end', async () => {
  const { streams } = await following({ tails: [tail(many(20))] })
  const g = geometry()
  expect(g.top).toBe(g.end)
  vi.stubGlobal('requestAnimationFrame', () => 0)
  vi.useFakeTimers()
  showTab('hidden')
  await flush()
  expect(streams[0]!.closed, 'nothing closes').toBe(false)
  await push(streams[0]!, linesEvent('c2', many(3, 20)))
  await flush()
  expect(texts()).toHaveLength(23)
  expect(g.top).toBe(g.end)
  expect(g.smooth).toBe(0)
})

// ── .20 Lines kept ──────────────────────────────────────────────────────

test('LW129.20: scrolled up, 10 000 lines are held before the oldest go; back at the end 2 000', async () => {
  const { streams } = await following({ tails: [tail(many(500))] })
  const g = geometry()
  g.set(100)
  await push(streams[0]!, GAP_EVENT, linesEvent('c2', many(9500, 500)))
  await waitFor(() => expect(texts()).toHaveLength(10_000), {
    timeout: 30_000,
  })
  expect(box()!.textContent, 'the gap row is not counted').not.toContain(
    en('logs-dropped'),
  )
  await push(streams[0]!, linesEvent('c3', many(3, 10_000)))
  await waitFor(() => expect(texts()[9999]).toBe('n10002'), {
    timeout: 30_000,
  })
  expect(texts()).toHaveLength(10_000)
  expect(texts()[0]).toBe('n3')
  await act(async () => g.set(g.end))
  await waitFor(() => expect(texts()).toHaveLength(2000), { timeout: 30_000 })
  expect(follow().checked).toBe(true)
  expect(texts()[0]).toBe('n8003')
  expect(within(box()!).getByText(en('logs-dropped'))).toBeTruthy()
}, 120_000)

// ── .21 to .24 Lost, trying again, back ─────────────────────────────────

test('LW129.21: a stream that ends is asked again after 2 s with the last cursor, On, nothing shown or announced', async () => {
  const ctx = await followingFake()
  await push(ctx.streams[0]!, linesEvent('c2', [line('gamma')]))
  await flush()
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(1900)
  expect(ctx.asked).toHaveLength(1)
  await tick(100)
  expect(ctx.asked.map((a) => a.cursor)).toEqual(['c1', 'c2'])
  expect(follow().checked).toBe(true)
  expect([strip(), status(), alertText()]).toEqual(['', '', ''])
  expect(texts()).toEqual(['alpha', 'beta', 'gamma'])
})

test('LW129.21: 45 s with no byte is a lost stream; a heartbeat restarts the 45 s', async () => {
  const ctx = await followingFake()
  await tick(30_000)
  await push(ctx.streams[0]!, HEARTBEAT)
  await flush()
  await tick(44_000)
  expect(ctx.streams[0]!.closed).toBe(false)
  await tick(1100)
  expect(ctx.streams[0]!.closed).toBe(true)
  await tick(2000)
  expect(ctx.asked).toHaveLength(2)
  expect(follow().checked).toBe(true)
})

test('LW129.21: off by scrolling, a lost stream is asked again with the last cursor and the switch stays off', async () => {
  const ctx = await followingFake({ tails: [tail(many(20))] })
  const g = geometry()
  await act(async () => g.set(100))
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(ctx.asked.map((a) => a.cursor)).toEqual(['c1', 'c1'])
  isOff()
  await push(ctx.streams[1]!, linesEvent('c2', many(2, 20)))
  await flush()
  expect(g.top).toBe(100)
})

test('LW129.22, .23: the tries come after 2, 4, 8, 16, then every 30 s without end, and the strip says once when the stream was lost', async () => {
  const ctx = await followingFake({
    streams: [undefined as never, ...Array<Answer>(7).fill(offline)],
  })
  await tick(5000)
  const lost = clock(new Date())
  await act(async () => ctx.streams[0]!.end())
  await flush()
  let n = 1
  for (const [i, s] of [2, 4, 8, 16, 30, 30, 30].entries()) {
    await tick(s * 1000 - 100)
    expect(ctx.asked, `no try before ${s} s`).toHaveLength(n)
    await tick(100)
    expect(ctx.asked, `try after ${s} s`).toHaveLength(++n)
    expect(follow().checked).toBe(true)
    if (i === 0) expect(strip()).toBe(en('logs-reconnecting', lost))
  }
  // The clock is past the minute the stream was lost in.
  expect(clock(new Date())).not.toBe(lost)
  expect(strip()).toBe(en('logs-reconnecting', lost))
  expect(alertText()).toBe('')
})

test('LW129.22: the wait is 2 s again once a stream stayed open 30 s', async () => {
  const last = held1()
  const ctx = await followingFake({
    streams: [undefined as never, offline, offline, last.answer],
  })
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  await tick(4000)
  await tick(8000)
  expect(ctx.asked).toHaveLength(4)
  await tick(31_000)
  await act(async () => last.stream.end())
  await flush()
  await tick(2000)
  expect(ctx.asked).toHaveLength(5)
})

test.each([
  ['an online event', () => window.dispatchEvent(new Event('online'))],
  ['the window becoming visible', () => showTab('visible')],
])('LW129.22: %s tries at once', async (_name, happen) => {
  const ctx = await followingFake({
    streams: [undefined as never, offline, offline],
  })
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(ctx.asked).toHaveLength(2)
  act(() => {
    happen()
  })
  await flush()
  expect(ctx.asked).toHaveLength(3)
})

test('LW129.23: a 503 log-unavailable shows api-log-unavailable in the strip instead', async () => {
  const ctx = await followingFake({
    streams: [undefined as never, refuse(503, 'log-unavailable')],
  })
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(strip()).toBe(en('api-log-unavailable'))
  expect(follow().checked).toBe(true)
})

test('LW129.24: when the stream opens again the strip empties, logs-reconnected is said, the missed lines follow and the focus stays', async () => {
  const back = held1()
  const ctx = await followingFake({
    streams: [undefined as never, offline, back.answer],
  })
  const download = within(main()).getByRole('button', {
    name: en('logs-download'),
  })
  download.focus()
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(strip()).not.toBe('')
  await tick(4000)
  expect(strip()).toBe('')
  expect(status()).toBe(en('logs-reconnected'))
  await push(back.stream, linesEvent('c2', [line('missed')]))
  await flush()
  expect(texts()).toEqual(['alpha', 'beta', 'missed'])
  expect(document.activeElement).toBe(download)
})

// ── .25 Too many, .26 Final answers ─────────────────────────────────────

test('LW129.25: 429 keeps the switch On, says so in the strip, asks every 30 s and at once when visible; the tail is usable', async () => {
  const full = refuse(429, 'log-streams-full')
  const ctx = await followingFake({ streams: [full, full, full] })
  expect(follow().checked).toBe(true)
  expect(strip()).toBe(en('api-log-streams-full'))
  expect(texts()).toEqual(['alpha', 'beta'])
  await tick(29_900)
  expect(ctx.asked).toHaveLength(1)
  await tick(100)
  expect(ctx.asked).toHaveLength(2)
  showTab('visible')
  await flush()
  expect(ctx.asked).toHaveLength(3)
  await tick(30_000)
  expect(ctx.streams, 'it starts by itself').toHaveLength(1)
  expect(strip()).toBe('')
})

test('LW129.26: 404 log-unknown turns Follow off, says so in the alert and keeps the lines', async () => {
  const { asked } = await following({
    streams: [refuse(404, 'log-unknown')],
  })
  await waitFor(() => expect(alertText()).toBe(en('api-log-unknown')))
  expect(follow().checked).toBe(false)
  expect(texts()).toEqual(['alpha', 'beta'])
  expect(asked).toHaveLength(1)
})

test('LW129.26: a 400 log-bad-cursor while off by scrolling replaces the lines, goes to the end and Follow is on', async () => {
  const ctx = await followingFake({
    tails: [tail(many(20)), tail(many(30, 100), 'c9')],
    streams: [undefined as never, refuse(400, 'log-bad-cursor')],
  })
  const g = geometry()
  await act(async () => g.set(100))
  isOff()
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(texts()[0]).toBe('n100')
  expect(follow().checked).toBe(true)
  expect(g.top).toBe(g.end)
})

test('LW129.26: a second 400 log-bad-cursor in a row is a failed try: On, asked again', async () => {
  const bad = refuse(400, 'log-bad-cursor')
  const ctx = await followingFake({ streams: [bad, bad] })
  expect(ctx.asked).toHaveLength(2)
  expect(follow().checked).toBe(true)
  await tick(30_000)
  expect(ctx.asked.length).toBeGreaterThan(2)
  expect(alertText()).toBe('')
})

// ── .27 No session at arrival ───────────────────────────────────────────

test('LW129.27: signed out, the window shows the sign-in page, and after it the same address shows the log', async () => {
  startAt('#/logs/manager')
  wire({ options: { session: 'signed-out' } })
  render(<App />)
  await screen.findByLabelText(en('signin-username'))
  signIn(main())
  await waitFor(() => expect(box()).not.toBeNull())
  expect(window.location.hash).toBe('#/logs/manager')
})

// ── .28, .29 The session ends ───────────────────────────────────────────

const ended = refuse(401, 'session-required')
const signInButton = () =>
  within(main()).getByRole('button', { name: en('session-sign-in') })

test('LW129.28: a 401 to the stream keeps lines, filter and switch, stops trying and offers Sign in in the strip, the focus unmoved', async () => {
  const ctx = await followingFake({ streams: [undefined as never, ended] })
  type('a')
  const download = within(main()).getByRole('button', {
    name: en('logs-download'),
  })
  download.focus()
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(texts()).toEqual(['alpha', 'beta'])
  expect(follow().checked).toBe(true)
  expect(strip()).toBe(en('logs-session-ended'))
  expect(signInButton().classList.contains('secondary')).toBe(true)
  expect(signInButton().closest('.logs-strip')).not.toBeNull()
  // 131 UL131.6: the icon inside the status span, the button its sibling.
  const span = main().querySelector('.logs-strip span[role="status"]')!
  expect(span.querySelector(':scope > svg:first-child')).not.toBeNull()
  expect(span.contains(signInButton())).toBe(false)
  expect(document.activeElement).toBe(download)
  await tick(120_000)
  expect(ctx.asked).toHaveLength(2)
})

test('LW129.28: a 401 to Download does the same', async () => {
  await following({ downloads: [ended] })
  fireEvent.click(
    within(main()).getByRole('button', { name: en('logs-download') }),
  )
  await waitFor(() => expect(strip()).toBe(en('logs-session-ended')))
  expect(signInButton()).toBeTruthy()
  expect(texts()).toEqual(['alpha', 'beta'])
})

test('LW129.29: after the dialog sign-in the strip empties, the stream opens with the held cursor and the box has the focus', async () => {
  const { asked, streams } = await following({ streams: [ended] })
  await waitFor(() => expect(strip()).toBe(en('logs-session-ended')))
  fireEvent.click(signInButton())
  signIn(await screen.findByRole('dialog'))
  await waitFor(() => expect(streams).toHaveLength(1))
  expect(asked.map((a) => a.cursor)).toEqual(['c1', 'c1'])
  await waitFor(() => expect(strip()).toBe(''))
  expect(document.activeElement).toBe(box())
  expect(texts()).toEqual(['alpha', 'beta'])
})

test('LW129.29: off by scrolling, the sign-in opens the stream and keeps the place and the switch', async () => {
  const ctx = await followingFake({
    tails: [tail(many(20))],
    streams: [undefined as never, ended],
  })
  const g = geometry()
  await act(async () => g.set(100))
  await act(async () => ctx.streams[0]!.end())
  await flush()
  await tick(2000)
  expect(strip()).toBe(en('logs-session-ended'))
  isOff()
  vi.useRealTimers()
  fireEvent.click(signInButton())
  signIn(await screen.findByRole('dialog'))
  await waitFor(() => expect(ctx.streams).toHaveLength(2))
  await waitFor(() => expect(strip()).toBe(''))
  isOff()
  expect(g.top).toBe(100)
  expect(document.activeElement).toBe(box())
})

test('LW129.29: off by the switch, neither the focus nor the sign-in opens a stream', async () => {
  const { asked } = await following({ downloads: [ended] })
  fireEvent.click(follow())
  fireEvent.click(
    within(main()).getByRole('button', { name: en('logs-download') }),
  )
  await waitFor(() => expect(strip()).toBe(en('logs-session-ended')))
  act(() => {
    window.dispatchEvent(new Event('focus'))
  })
  fireEvent.click(signInButton())
  signIn(await screen.findByRole('dialog'))
  await waitFor(() => expect(strip()).toBe(''))
  await flush()
  expect(asked).toHaveLength(1)
  expect(follow().checked).toBe(false)
})

test('LW129.29: Cancel leaves all as it was, the focus on the button', async () => {
  const { asked } = await following({ streams: [ended] })
  await waitFor(() => expect(strip()).toBe(en('logs-session-ended')))
  signInButton().focus()
  fireEvent.click(signInButton())
  const dialog = await screen.findByRole('dialog')
  fireEvent.click(
    within(dialog).getByRole('button', { name: en('signin-cancel') }),
  )
  await waitFor(() => expect(screen.queryByRole('dialog')).toBeNull())
  expect(strip()).toBe(en('logs-session-ended'))
  expect(document.activeElement).toBe(signInButton())
  expect(asked).toHaveLength(1)
})

test.each([
  [
    'the window getting the focus',
    () => window.dispatchEvent(new Event('focus')),
  ],
  ['the window becoming visible', () => showTab('visible')],
])(
  'LW129.29: %s tries the stream once while the sign-in is asked for; a 401 changes nothing',
  async (_name, happen) => {
    const { asked, streams } = await following({ streams: [ended, ended] })
    await waitFor(() => expect(strip()).toBe(en('logs-session-ended')))
    act(() => {
      happen()
    })
    await flush()
    expect(asked).toHaveLength(2)
    expect(strip()).toBe(en('logs-session-ended'))
    act(() => {
      happen()
    })
    await flush()
    expect(streams).toHaveLength(1)
    expect(strip(), 'signed in elsewhere').toBe('')
  },
)

// ── .31 The session lives ───────────────────────────────────────────────

/** `minutes` of a quiet stream: a heartbeat every 15 s. */
async function beats(
  stream: ReturnType<typeof fakeStream>,
  minutes: number,
  extra = 0,
) {
  for (let i = 0; i < minutes * 4 + extra; i++) {
    await tick(15_000)
    await push(stream, HEARTBEAT)
    await flush()
  }
}

test('LW129.31: the first chunk 5 minutes after the last tail read sends one more, and its lines are dropped', async () => {
  const ctx = await followingFake({
    tails: [tail(), tail([line('not to show')])],
  })
  await beats(ctx.streams[0]!, 5, -1)
  expect(ctx.tailReads).toHaveLength(1)
  await beats(ctx.streams[0]!, 0, 1)
  expect(ctx.tailReads).toHaveLength(2)
  expect(texts()).toEqual(['alpha', 'beta'])
  await beats(ctx.streams[0]!, 5, -1)
  expect(ctx.tailReads).toHaveLength(2)
  await beats(ctx.streams[0]!, 0, 1)
  expect(ctx.tailReads).toHaveLength(3)
})

test('LW129.30, .31: off by scrolling the stream stays open and its chunks still renew the session', async () => {
  const ctx = await followingFake({ tails: [tail(many(20))] })
  const g = geometry()
  await act(async () => g.set(100))
  isOff()
  await beats(ctx.streams[0]!, 5)
  expect(ctx.streams[0]!.closed).toBe(false)
  expect(ctx.tailReads).toHaveLength(2)
})

test('LW129.31: one read at a time', async () => {
  const h = held()
  const ctx = await followingFake({ tails: [tail(), h.answer] })
  await beats(ctx.streams[0]!, 5)
  await push(ctx.streams[0]!, HEARTBEAT, linesEvent('c2', [line('x')]))
  await flush()
  expect(ctx.tailReads).toHaveLength(2)
})

test('LW129.31: a 401 to that read is ignored, and tried again 5 minutes later', async () => {
  const ctx = await followingFake({ tails: [tail(), ended] })
  await beats(ctx.streams[0]!, 5)
  expect(ctx.tailReads).toHaveLength(2)
  expect(strip()).toBe('')
  expect(texts()).toEqual(['alpha', 'beta'])
  await beats(ctx.streams[0]!, 5)
  expect(ctx.tailReads).toHaveLength(3)
})

test('LW129.31: a 403 session-not-administrator to that read takes the removed path', async () => {
  const ctx = await followingFake({
    tails: [tail(), refuse(403, 'session-not-administrator')],
  })
  await beats(ctx.streams[0]!, 5)
  expect(within(main()).getByText(en('session-revoked'))).toBeTruthy()
  expect(box()).toBeNull()
})

test('LW129.31: no chunk, no read: with Follow off no time and no timer sends one', async () => {
  const ctx = await followingFake()
  fireEvent.click(follow())
  await flush()
  await tick(20 * 60_000)
  expect(ctx.tailReads).toHaveLength(1)
})

// ── .32 A new run ───────────────────────────────────────────────────────

test('LW129.32: a restarted event is shown as a gap is', async () => {
  const { streams } = await following()
  await push(streams[0]!, RESTARTED_EVENT, linesEvent('c2', [line('new run')]))
  await waitFor(() => expect(texts()).toContain('new run'))
  const rows = Array.from(box()!.querySelectorAll('.log-line, .log-gap')).map(
    (r) =>
      r.classList.contains('log-gap') ? 'GAP' : r.lastElementChild!.textContent,
  )
  expect(rows).toEqual(['alpha', 'beta', 'GAP', 'new run'])
})

test('LW129.17: Off closes the stream and says so; On again opens and says so', async () => {
  const { streams, asked } = await following()
  fireEvent.click(follow())
  await waitFor(() => expect(streams[0]!.closed).toBe(true))
  expect(status()).toBe(en('logs-follow-stopped'))
  fireEvent.click(follow())
  await waitFor(() => expect(status()).toBe(en('logs-follow-started')))
  expect(asked).toHaveLength(2)
})

test('131 UL131.6: the sheet gives the icon inside the strip text the alert icon rule (sheet text)', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const heads = [...css.matchAll(/([^{}]+)\{/g)].map((m) =>
    m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' ')),
  )
  const rule = heads.find((s) => s.includes('.logs-alert > .icon'))
  expect(rule).toContain('.logs-strip > span > .icon')
})
