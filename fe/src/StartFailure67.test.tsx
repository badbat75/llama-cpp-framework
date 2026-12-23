// Brief 67, slice BLs5a (fe/briefs/67-start-failure-and-devices.md, Part A,
// criteria 67 SF.1 to SF.11): a start that fails says why. The instance page
// shows the reason under the state, the run alert carries it for a screen
// reader, and the Overview's tile follows its own run to the same outcome.
// SF.12 (the UX check's three states) is not here: it lives in fe/ux.
//
// The rows are the shape the bff answers (crates/bff/src/lib.rs `failure_value`,
// BLs4, f9cd3213): `failure` is `{key, args}` on a failed row, `null` otherwise,
// and the keys are the five of brief A1. The whole app renders against a fake
// bff; the page's and the tile's polls run on fake timers, so the second of
// each read is exact.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  before,
  deferred,
  en,
  fakeBff,
  reply,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

// The reason of the bind failure the brief quotes (A2), as the engine's first
// error line the manager sends (the line as data).
const LINE =
  "srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580"

/** An instance row as the bff answers it, with its `failure` (BLs4). */
type Row = Instance & { failure?: unknown }

/** A failed `default` row with the engine's line as its reason. */
function failedLine(): Row {
  return {
    id: 'default',
    label: 'default',
    engine: 'llama.cpp',
    state: 'failed',
    port: 8580,
    failure: { key: 'instance-failed-line', args: [LINE] },
  }
}

/** The `default` row in `state`, with no reason. */
function row(state: string): Row {
  return {
    id: 'default',
    label: 'default',
    engine: 'llama.cpp',
    state,
    port: 8580,
  }
}

/** The failed row with `failure` in place of its reason. */
function withFailure(failure: unknown): Row {
  return { ...failedLine(), failure }
}

const CODER: Row = {
  id: 'coder',
  label: 'coder',
  engine: 'llama.cpp',
  state: 'inactive',
}

afterEach(() => {
  // Unmount first, so the page and the tile clear their timers; then drop the
  // fake clock, so no poll reaches the next test.
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers (the RunControls.test.tsx and OverviewRun.test.tsx pattern) ──

/** Fake timers for the page's and the tile's polls; setImmediate and the
 * microtasks stay real, so fetch's bodies are read as usual. */
function fakeClock() {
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

/** Lets every answer and render that is due now land; the clock stays. */
async function flush() {
  await act(async () => {
    for (let i = 0; i < 6; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

/** Moves the clock by `ms` in one step, then flushes. */
async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await flush()
}

/** The app at `hash` on the fake clock, loaded. */
async function openClock(options: BffOptions, hash: string) {
  fakeClock()
  startAt(hash)
  const bff = fakeBff(options)
  render(<App />)
  await flush()
  return { bff, main: screen.getByRole('main') }
}

/** The app at `hash` on the real clock, loaded (no poll is waited on). */
async function openStatic(options: BffOptions, hash: string) {
  startAt(hash)
  const bff = fakeBff(options)
  render(<App />)
  const main = await screen.findByRole('main')
  await waitFor(() =>
    expect(
      main.querySelector('p.run-status'),
      'the instance has loaded',
    ).not.toBeNull(),
  )
  return { bff, main }
}

/** How many GET /api/instances were sent. */
function reads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', '/api/instances').length
}

/** The instance page's Start, Stop, Restart, in that order. */
function runButtons(main: HTMLElement): HTMLButtonElement[] {
  return ['run-start', 'run-stop', 'run-restart'].map(
    (k) =>
      within(main).getByRole('button', { name: en(k) }) as HTMLButtonElement,
  )
}

function button(main: HTMLElement, key: string): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: en(key),
  }) as HTMLButtonElement
}

/** Which of Start, Stop, Restart are aria-disabled, as [start, stop, restart]. */
function inactiveSet(main: HTMLElement): boolean[] {
  return runButtons(main).map((b) => b.getAttribute('aria-disabled') === 'true')
}

/** The page's run status line (the one `p.run-status`). */
function runStatus(main: HTMLElement): HTMLElement {
  const status = main.querySelector<HTMLElement>('p.run-status')
  expect(status, 'the run status line').not.toBeNull()
  return status!
}

/** The page's state paragraph, the one that reads "State: <label>". */
function stateLine(main: HTMLElement, label: string): HTMLElement {
  const found = Array.from(main.querySelectorAll<HTMLElement>('p')).filter(
    (p) => (p.textContent ?? '').includes(`State: ${label}`),
  )
  expect(found, `the state paragraph State: ${label}`).toHaveLength(1)
  return found[0]!
}

/** The Overview's tile of instance `id`, found by the address its link leads to. */
function tileOf(main: HTMLElement, id: string): HTMLElement {
  const link = main.querySelector<HTMLAnchorElement>(
    `a.tile-id[href="#/instances/${id}"]`,
  )
  expect(link, `the tile link of ${id}`).not.toBeNull()
  return link!.closest<HTMLElement>('li.tile')!
}

/** The tile verb `key` of instance `id`, named "<word> <id>" (24 A1.3). */
function tileButton(
  tile: HTMLElement,
  key: string,
  id: string,
): HTMLButtonElement {
  return within(tile).getByRole('button', {
    name: `${en(key)} ${id}`,
  }) as HTMLButtonElement
}

/** The tile's one status line. */
function tileStatus(tile: HTMLElement): HTMLElement {
  const all = within(tile).queryAllByRole('status')
  expect(all, 'one status line in the tile').toHaveLength(1)
  return all[0]!
}

/** The run alert of a failed start with a reason: the outcome, then the reason
 * (visually hidden), both in its text, in that order (67 SF.5). */
function expectOutcomeAlert(alert: HTMLElement, line: string) {
  const text = alert.textContent ?? ''
  expect(
    text.startsWith('llama-server did not start.'),
    'the outcome comes first',
  ).toBe(true)
  expect(text.endsWith(`Reason: ${line}`), 'the reason comes after it').toBe(
    true,
  )
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

// ── 67 SF.1: the bff's `failure` is read as {key, args} or nothing ───────

test.each<[string, unknown]>([
  ['an unknown key', { key: 'instance-failed-unknown', args: ['x'] }],
  ['args that are not strings', { key: 'instance-failed-line', args: [1] }],
  ['no args', { key: 'instance-failed-line' }],
  [
    'args that are not an array',
    { key: 'instance-failed-exit-code', args: '1' },
  ],
  ['a string, not an object', 'instance-failed-line'],
  ['null', null],
])(
  '67 SF.1: a failed row whose failure is %s shows no reason line',
  async (_label, failure) => {
    const { main } = await openStatic(
      { instances: [withFailure(failure)] },
      '#/instances/default',
    )
    expect(stateLine(main, 'Failed'), 'the row is Failed').toBeTruthy()
    expect(
      main.querySelector('p.instance-failure'),
      'no reason line',
    ).toBeNull()
  },
)

test.each(['active', 'inactive', 'activating', 'deactivating'])(
  '67 SF.1: a row in %s keeps no reason, whatever its failure holds',
  async (state) => {
    const { main } = await openStatic(
      { instances: [{ ...failedLine(), state }] },
      '#/instances/default',
    )
    expect(
      main.querySelector('p.instance-failure'),
      'no reason line',
    ).toBeNull()
  },
)

// ── 67 SF.2: the instance page's reason line ─────────────────────────────

test('67 SF.2: a failed row with instance-failed-line: a p.instance-failure right after the state paragraph reads the line whole, the line in a span.mono, with no role and no aria-live', async () => {
  const { main } = await openStatic(
    { instances: [failedLine()] },
    '#/instances/default',
  )
  const reason = main.querySelector<HTMLElement>('p.instance-failure')
  expect(reason, 'the reason line').not.toBeNull()
  expect(reason!.textContent).toBe(`Reason: ${LINE}`)
  expect(
    reason!.querySelector('span.mono')?.textContent,
    'the line is engine output',
  ).toBe(LINE)
  expect(reason!.getAttribute('role'), 'no role').toBeNull()
  expect(reason!.getAttribute('aria-live'), 'no aria-live').toBeNull()
  expect(
    reason!.previousElementSibling?.contains(stateLine(main, 'Failed')),
    'right after the state row (120 FU120.6), which holds the state paragraph',
  ).toBe(true)
  const stale = main.querySelector('.stale-state')
  if (stale !== null)
    expect(before(reason!, stale), 'before the stale-state region').toBe(true)
})

test.each([
  [
    'instance-failed-exit-code',
    ['1'],
    'Reason: llama-server exited with code 1.',
  ],
  [
    'instance-failed-signal',
    ['9'],
    'Reason: llama-server was ended by signal 9.',
  ],
  [
    'instance-failed-timeout',
    [],
    'Reason: llama-server did not become ready in time.',
  ],
  [
    'instance-failed-other',
    ['oom-kill'],
    'Reason: The service ended the run with result oom-kill.',
  ],
])(
  '67 SF.2: a failed row with %s reads its keyed text in the body font, with no span.mono',
  async (key, args, text) => {
    const { main } = await openStatic(
      { instances: [withFailure({ key, args })] },
      '#/instances/default',
    )
    const reason = main.querySelector<HTMLElement>('p.instance-failure')
    expect(reason, 'the reason line').not.toBeNull()
    expect(reason!.textContent).toBe(text)
    expect(
      reason!.querySelector('span.mono'),
      'a keyed text is not engine output',
    ).toBeNull()
  },
)

// ── 67 SF.3: the Overview tile's reason line ─────────────────────────────

test('67 SF.3: the Overview tile of a failed row has p.tile-failure, the next sibling of .tile-head, reading the same Reason line', async () => {
  startAt('#/')
  fakeBff({ instances: [failedLine(), CODER] })
  render(<App />)
  const main = await screen.findByRole('main')
  await waitFor(() =>
    expect(main.querySelector('li.tile'), 'the tiles').not.toBeNull(),
  )
  const tile = tileOf(main, 'default')
  const reason = tile.querySelector<HTMLElement>('p.tile-failure')
  expect(reason, 'the tile reason line').not.toBeNull()
  expect(
    tile.querySelector('.tile-head')!.nextElementSibling,
    'right after the head row',
  ).toBe(reason)
  expect(reason!.textContent).toBe(`Reason: ${LINE}`)
})

// ── 67 SF.4: the settling of a start and a restart (pins today's rule) ───

test('67 SF.4: Start: reads activating, activating, active keep the status at run-starting and the verbs aria-disabled until the third read, then run-started', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive')] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  bff.setInstances([row('activating')])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-starting'))
  expect(inactiveSet(main), 'all three inactive while starting').toEqual([
    true,
    true,
    true,
  ])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-starting'))
  expect(inactiveSet(main)).toEqual([true, true, true])
  bff.setInstances([row('active')])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-started'))
  expect(inactiveSet(main)).toEqual([true, false, false])
})

test('67 SF.4: Restart: reads deactivating, deactivating, active keep the status at run-restarting until the third read, then run-restarted', async () => {
  const { bff, main } = await openClock(
    { instances: [row('active')] },
    '#/instances/default',
  )
  press(button(main, 'run-restart'))
  await flush()
  bff.setInstances([row('deactivating')])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-restarting'))
  expect(inactiveSet(main)).toEqual([true, true, true])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-restarting'))
  bff.setInstances([row('active')])
  await advance(1000)
  expect(runStatus(main).textContent).toBe(en('run-restarted'))
})

// ── 67 SF.5: a start that fails: the alert carries the reason ────────────

test('67 SF.5: Start, activating then failed with a line: the status line is empty; one role=alert reads llama-server did not start. with a visually hidden Reason line, the alert text is both in that order', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive')] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  bff.setInstances([row('activating')])
  await advance(1000)
  bff.setInstances([failedLine()])
  await advance(1000)
  expect(runStatus(main).textContent, 'the status line is empty').toBe('')
  const alerts = within(main).getAllByRole('alert')
  expect(alerts, 'one alert').toHaveLength(1)
  const hidden = alerts[0]!.querySelector('.visually-hidden')
  expect(hidden, 'the reason is visually hidden in the alert').not.toBeNull()
  expect(hidden!.textContent).toBe(`Reason: ${LINE}`)
  expectOutcomeAlert(alerts[0]!, LINE)
})

test('67 SF.5: Start, failed with failure null: the alert reads run-ended-failed with no hidden element, the status line is empty', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive')] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  bff.setInstances([row('activating')])
  await advance(1000)
  bff.setInstances([row('failed')])
  await advance(1000)
  expect(runStatus(main).textContent, 'the status line is empty').toBe('')
  const alerts = within(main).getAllByRole('alert')
  expect(alerts, 'one alert').toHaveLength(1)
  expect(alerts[0]!.textContent).toBe(en('run-ended-failed'))
  expect(
    alerts[0]!.querySelector('.visually-hidden'),
    'no hidden reason',
  ).toBeNull()
})

// ── 67 SF.6: focus stays on the pressed verb to the Failed outcome ───────

test('67 SF.6: from the click to the Failed outcome the pressed verb keeps focus, no verb gets disabled, and after Failed Start is active while Stop and Restart are aria-disabled', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive')] },
    '#/instances/default',
  )
  const start = button(main, 'run-start')
  press(start)
  await flush()
  expect(document.activeElement, 'focus on the pressed verb').toBe(start)
  expect(
    runButtons(main).map((b) => b.disabled),
    'no verb is disabled',
  ).toEqual([false, false, false])
  bff.setInstances([row('activating')])
  await advance(1000)
  expect(document.activeElement, 'focus still on Start while starting').toBe(
    start,
  )
  expect(runButtons(main).map((b) => b.disabled)).toEqual([false, false, false])
  bff.setInstances([failedLine()])
  await advance(1000)
  expect(document.activeElement, 'focus still on Start after Failed').toBe(
    start,
  )
  expect(runButtons(main).map((b) => b.disabled)).toEqual([false, false, false])
  expect(
    inactiveSet(main),
    'Start active, Stop and Restart aria-disabled',
  ).toEqual([false, true, true])
})

// ── 67 SF.7: an old reason never reads as the new run's ──────────────────

test('67 SF.7: a click on Start hides the reason line at once, a read still saying failed with the old reason does not show it, and a read settling the run as failed with reason B shows B', async () => {
  const { bff, main } = await openClock(
    { instances: [failedLine()] },
    '#/instances/default',
  )
  expect(
    main.querySelector('p.instance-failure')?.textContent,
    'the old reason shows first',
  ).toBe(`Reason: ${LINE}`)
  press(button(main, 'run-start'))
  await flush()
  expect(
    main.querySelector('p.instance-failure'),
    'hidden at once after the click',
  ).toBeNull()
  // The read still answers Failed with the old reason A: the run has no outcome yet.
  bff.setInstances([failedLine()])
  await advance(1000)
  expect(
    main.querySelector('p.instance-failure'),
    'the old reason stays hidden',
  ).toBeNull()
  const newLine = 'srv start: bind failed on port 9999'
  bff.setInstances([
    withFailure({ key: 'instance-failed-line', args: [newLine] }),
  ])
  await advance(1000)
  expect(
    main.querySelector('p.instance-failure')?.textContent,
    'the new reason B shows',
  ).toBe(`Reason: ${newLine}`)
})

// ── 67 SF.8: the Overview tile follows its own run ───────────────────────

test('67 SF.8: the tile follows its run: after Start the tile reads once per second while the answers say activating, and at failed with a line it shows the alert and the reason line and sends no more reads', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive'), CODER] },
    '#/',
  )
  bff.setInstances([row('activating'), CODER])
  const tile = tileOf(main, 'default')
  press(tileButton(tile, 'run-start', 'default'))
  await flush()
  const n = reads(bff)
  for (let s = 1; s <= 3; s++) {
    await advance(1000)
    expect(reads(bff), `one read at ${s} s`).toBe(n + s)
    expect(tileStatus(tileOf(main, 'default')).textContent).toBe(
      en('run-starting'),
    )
  }
  bff.setInstances([failedLine(), CODER])
  await advance(1000)
  const settled = tileOf(main, 'default')
  expect(
    settled.querySelector('p.tile-failure')?.textContent,
    'the tile reason',
  ).toBe(`Reason: ${LINE}`)
  const alerts = within(settled).getAllByRole('alert')
  expect(alerts, 'the tile alert').toHaveLength(1)
  expectOutcomeAlert(alerts[0]!, LINE)
  expect(reads(bff), 'the outcome read is the last one').toBe(n + 4)
  // 131 UL131.8: the follow is over; the Overview's own poll, every 5 s.
  await advance(5000)
  await advance(5000)
  expect(reads(bff), 'the Overview poll in the next 10 s').toBe(n + 6)
})

test('67 SF.8: the tile follows its run to active: the status reads run-started', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive'), CODER] },
    '#/',
  )
  bff.setInstances([row('activating'), CODER])
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  await advance(1000)
  bff.setInstances([row('active'), CODER])
  await advance(1000)
  expect(tileStatus(tileOf(main, 'default')).textContent).toBe(
    en('run-started'),
  )
})

// ── 67 SF.9: the tile's 60 s deadline and the end of its reads ───────────

test('67 SF.9: answers that stay activating for 60 s after the 204 end the tile follow with run-requested and its run-open-page link, and no read after it', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive'), CODER] },
    '#/',
  )
  bff.setInstances([row('activating'), CODER])
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  const n = reads(bff)
  await advance(59_000)
  expect(reads(bff), 'a read each second until 59 s').toBe(n + 59)
  expect(tileStatus(tileOf(main, 'default')).textContent).toBe(
    en('run-starting'),
  )
  await advance(1000)
  const status = tileStatus(tileOf(main, 'default'))
  expect(status.textContent, 'the deadline line').toContain(en('run-requested'))
  const link = status.querySelector('a[href="#/instances/default"]')
  expect(link, 'the line links the instance page').not.toBeNull()
  expect(link!.textContent).toBe(en('run-open-page'))
  expect(reads(bff), 'no read at the deadline or after').toBe(n + 59)
  // 131 UL131.8: the last answer came at 59 s: the poll reads at 64 and 69 s.
  await advance(4000)
  expect(reads(bff)).toBe(n + 60)
  await advance(6000)
  expect(reads(bff)).toBe(n + 61)
})

test('67 SF.9: the tile reads stop when the Overview is left: after unmount no read is sent', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive'), CODER] },
    '#/',
  )
  bff.setInstances([row('activating'), CODER])
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  await advance(2000)
  const n = reads(bff)
  cleanup()
  await advance(5000)
  expect(reads(bff), 'no read after the Overview is left').toBe(n)
})

// ── 67 SF.10: the six strings of A3 ──────────────────────────────────────

test('67 SF.10: en_US.json holds the six keys of brief A3 with their English', () => {
  const s = strings as Record<string, string | undefined>
  expect(s['instance-failure']).toBe('Reason: {0}')
  expect(s['api-instance-failed-exit-code']).toBe(
    'llama-server exited with code {0}.',
  )
  expect(s['api-instance-failed-signal']).toBe(
    'llama-server was ended by signal {0}.',
  )
  expect(s['api-instance-failed-timeout']).toBe(
    'llama-server did not become ready in time.',
  )
  expect(s['api-instance-failed-other']).toBe(
    'The service ended the run with result {0}.',
  )
  expect(s['run-failed']).toBe('llama-server did not start.')
})

// ── 67 SF.11: the reason lines wrap ──────────────────────────────────────
// jsdom applies no sheet and draws no boxes, so the stylesheet is read as text
// (as Reflow.test.ts does). The sideways scroll at 320 px is left to the UX
// check (SF.12), which this file cannot see.

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const RULES = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  selectors: m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' ')),
  body: m[2]!,
}))

describe('67 SF.11: the reason lines wrap', () => {
  test.each(['instance-failure', 'tile-failure'])(
    '67 SF.11: p.%s computes overflow-wrap: anywhere and min-width: 0',
    (name) => {
      const mine = RULES.filter((r) =>
        r.selectors.some((s) => s.endsWith(`.${name}`)),
      )
      expect(mine, `a rule addresses .${name}`).not.toHaveLength(0)
      const bodies = mine.map((r) => r.body).join(';')
      expect(bodies, 'overflow-wrap').toMatch(/overflow-wrap\s*:\s*anywhere/)
      expect(bodies, 'min-width').toMatch(/min-width\s*:\s*0(px)?\b/)
    },
  )
})

// ── BLs5a review: the follow's end, the missing argument, the gate's gaps ─

const NEWER = 'srv start: bind failed on port 9999'

test('67 SF.9b: the tile unmounted while its POST is pending starts no follow: the 2xx that comes after reads nothing and warns of nothing', async () => {
  const gate = deferred()
  const warn = vi.spyOn(console, 'error').mockImplementation(() => {})
  const { bff, main } = await openClock(
    { instances: [row('inactive'), CODER], run: () => gate.promise },
    '#/',
  )
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  const n = reads(bff)
  cleanup()
  gate.resolve(reply(204))
  await advance(5000)
  expect(reads(bff), 'no read after the late 2xx').toBe(n)
  expect(
    warn,
    'no warning of a state set after the unmount',
  ).not.toHaveBeenCalled()
  warn.mockRestore()
})

// ── 67 SF.1 (coordinator decision): a key with its argument missing ──────

test.each([
  'instance-failed-line',
  'instance-failed-exit-code',
  'instance-failed-signal',
  'instance-failed-other',
])(
  '67 SF.1b: a failed row with %s and no argument names no reason: the page shows no line',
  async (key) => {
    const { main } = await openStatic(
      { instances: [withFailure({ key, args: [] })] },
      '#/instances/default',
    )
    expect(stateLine(main, 'Failed'), 'the row is Failed').toBeTruthy()
    expect(main.querySelector('p.instance-failure'), 'no line').toBeNull()
  },
)

test.each([
  'instance-failed-line',
  'instance-failed-exit-code',
  'instance-failed-signal',
  'instance-failed-other',
])(
  '67 SF.1b: the Overview tile of a failed row with %s and no argument shows no line',
  async (key) => {
    startAt('#/')
    fakeBff({ instances: [withFailure({ key, args: [] }), CODER] })
    render(<App />)
    const main = await screen.findByRole('main')
    await waitFor(() => tileOf(main, 'default'))
    expect(
      tileOf(main, 'default').querySelector('p.tile-failure'),
      'no line',
    ).toBeNull()
  },
)

test('67 SF.1b: a start that ends failed with the argument missing falls back to run-ended-failed, as a failure null does', async () => {
  const { bff, main } = await openClock(
    { instances: [row('inactive')] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  bff.setInstances([row('activating')])
  await advance(1000)
  bff.setInstances([
    withFailure({ key: 'instance-failed-exit-code', args: [] }),
  ])
  await advance(1000)
  const alerts = within(main).getAllByRole('alert')
  expect(alerts, 'one alert').toHaveLength(1)
  expect(alerts[0]!.textContent).toBe(en('run-ended-failed'))
  expect(alerts[0]!.querySelector('.visually-hidden')).toBeNull()
})

test('67 SF.1b: instance-failed-timeout needs no argument: its row shows the keyed line', async () => {
  const { main } = await openStatic(
    { instances: [withFailure({ key: 'instance-failed-timeout', args: [] })] },
    '#/instances/default',
  )
  expect(main.querySelector('p.instance-failure')?.textContent).toBe(
    en('instance-failure', en('api-instance-failed-timeout')),
  )
})

// ── 67 SF.7 gaps: the tile's gate, the deadline, a later same reason ─────

test('67 SF.7b: the tile: a read still failed with the old reason settles nothing and shows no reason; a read with reason B settles with B', async () => {
  const { bff, main } = await openClock(
    { instances: [failedLine(), CODER] },
    '#/',
  )
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  expect(
    tileOf(main, 'default').querySelector('p.tile-failure'),
    'hidden at once after the click',
  ).toBeNull()
  const n = reads(bff)
  await advance(2000)
  expect(reads(bff), 'the follow keeps reading').toBeGreaterThan(n)
  const tile = tileOf(main, 'default')
  expect(
    tile.querySelector('p.tile-failure'),
    'old reason stays hidden',
  ).toBeNull()
  expect(within(tile).queryAllByRole('alert'), 'no alert').toHaveLength(0)
  expect(tileStatus(tile).textContent).toBe(en('run-starting'))
  bff.setInstances([
    withFailure({ key: 'instance-failed-line', args: [NEWER] }),
    CODER,
  ])
  await advance(1000)
  const settled = tileOf(main, 'default')
  expect(settled.querySelector('p.tile-failure')?.textContent).toBe(
    `Reason: ${NEWER}`,
  )
  expectOutcomeAlert(within(settled).getAllByRole('alert')[0]!, NEWER)
})

test('67 SF.7c: the page: reads that keep saying failed with the old reason to the deadline end the gate: the reason shows again at 60 s', async () => {
  const { main } = await openClock(
    { instances: [failedLine()] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  await advance(30_000)
  expect(main.querySelector('p.instance-failure'), 'hidden at 30 s').toBeNull()
  await advance(30_000)
  expect(
    main.querySelector('p.instance-failure')?.textContent,
    'shown at the deadline',
  ).toBe(`Reason: ${LINE}`)
})

test('67 SF.7c: the tile: reads that keep saying failed with the old reason to the deadline end the gate: the reason shows again at 60 s', async () => {
  const { main } = await openClock({ instances: [failedLine(), CODER] }, '#/')
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  await advance(30_000)
  expect(
    tileOf(main, 'default').querySelector('p.tile-failure'),
    'hidden at 30 s',
  ).toBeNull()
  await advance(30_000)
  expect(
    tileOf(main, 'default').querySelector('p.tile-failure')?.textContent,
    'shown at the deadline',
  ).toBe(`Reason: ${LINE}`)
})

test('67 SF.7d: the page: failed with reason A, Start, an activating read, then failed with the same A: the run ends Failed and A shows', async () => {
  const { bff, main } = await openClock(
    { instances: [failedLine()] },
    '#/instances/default',
  )
  press(button(main, 'run-start'))
  await flush()
  bff.setInstances([row('activating')])
  await advance(1000)
  bff.setInstances([failedLine()])
  await advance(1000)
  expect(main.querySelector('p.instance-failure')?.textContent).toBe(
    `Reason: ${LINE}`,
  )
  expectOutcomeAlert(within(main).getAllByRole('alert')[0]!, LINE)
})

test('67 SF.7d: the tile: failed with reason A, Start, an activating read, then failed with the same A: the run ends Failed and A shows', async () => {
  const { bff, main } = await openClock(
    { instances: [failedLine(), CODER] },
    '#/',
  )
  press(tileButton(tileOf(main, 'default'), 'run-start', 'default'))
  await flush()
  bff.setInstances([row('activating'), CODER])
  await advance(1000)
  bff.setInstances([failedLine(), CODER])
  await advance(1000)
  const tile = tileOf(main, 'default')
  expect(tile.querySelector('p.tile-failure')?.textContent).toBe(
    `Reason: ${LINE}`,
  )
  expectOutcomeAlert(within(tile).getAllByRole('alert')[0]!, LINE)
})
