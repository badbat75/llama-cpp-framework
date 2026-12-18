// Brief 67, slice BLs5c (fe/briefs/67-start-failure-and-devices.md, Part D,
// criteria 67 SC.1 to SC.8): the run a failure belongs to. The bff's failed row
// carries `failure.run` (BLs5d, 67 SD.2: `{key, args, run}`, `run` left out
// when there is none); the gate of 67 SF.7 compares it, so a retry that fails
// with the same line settles on its first read. SC.9 (the UX check) lives in
// fe/ux. The whole app renders against a fake bff on fake timers, as
// StartFailure67.test.tsx does.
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
import { failureIn } from './InstanceFailure.tsx'
import strings from './strings/en_US.json'
import {
  en,
  fakeBff,
  startAt,
  type BffOptions,
  type Instance,
} from './test/bff.ts'

const LINE =
  "srv start: couldn't bind HTTP server socket, hostname: ::, port: 8580"
const OTHER = 'srv start: bind failed on port 9999'

type Row = Instance & { failure?: unknown }

/** The failed `default` row with the engine's line and, when given, its run. */
function failed(run?: unknown, line: string = LINE): Row {
  const failure: Record<string, unknown> = {
    key: 'instance-failed-line',
    args: [line],
  }
  if (run !== undefined) failure.run = run
  return {
    id: 'default',
    label: 'default',
    engine: 'llama.cpp',
    state: 'failed',
    port: 8580,
    failure,
  }
}

function row(state: string): Row {
  return {
    id: 'default',
    label: 'default',
    engine: 'llama.cpp',
    state,
    port: 8580,
  }
}

const CODER: Row = {
  id: 'coder',
  label: 'coder',
  engine: 'llama.cpp',
  state: 'inactive',
}

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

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

async function flush() {
  await act(async () => {
    for (let i = 0; i < 6; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
  })
  await flush()
}

async function openClock(options: BffOptions, hash: string) {
  fakeClock()
  startAt(hash)
  const bff = fakeBff(options)
  render(<App />)
  await flush()
  return { bff, main: screen.getByRole('main') }
}

function reads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', '/api/instances').length
}

function button(main: HTMLElement, key: string): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: en(key),
  }) as HTMLButtonElement
}

function inactiveSet(main: HTMLElement): boolean[] {
  return ['run-start', 'run-stop', 'run-restart'].map(
    (k) => button(main, k).getAttribute('aria-disabled') === 'true',
  )
}

function runStatus(main: HTMLElement): HTMLElement {
  const status = main.querySelector<HTMLElement>('p.run-status')
  expect(status, 'the run status line').not.toBeNull()
  return status!
}

function tileOf(main: HTMLElement, id: string): HTMLElement {
  const link = main.querySelector<HTMLAnchorElement>(
    `a.tile-id[href="#/instances/${id}"]`,
  )
  expect(link, `the tile link of ${id}`).not.toBeNull()
  return link!.closest<HTMLElement>('li.tile')!
}

function tileButton(tile: HTMLElement, key: string): HTMLButtonElement {
  return within(tile).getByRole('button', {
    name: `${en(key)} default`,
  }) as HTMLButtonElement
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

/** The alert's text starts with `outcome` and ends with the hidden reason. */
function expectAlert(alert: HTMLElement, outcome: string, line: string) {
  const text = alert.textContent ?? ''
  expect(text.startsWith(outcome), `the alert starts with ${outcome}`).toBe(
    true,
  )
  expect(text.endsWith(`Reason: ${line}`), 'the hidden reason ends it').toBe(
    true,
  )
  expect(alert.querySelector('.visually-hidden')?.textContent).toBe(
    `Reason: ${line}`,
  )
}

// ── 67 SC.1: failureIn keeps a run that is a non-empty string ────────────

describe('67 SC.1: failureIn and run', () => {
  const base = { key: 'instance-failed-line', args: ['x'] }

  test('67 SC.1: a non-empty string run is kept beside key and args', () => {
    expect(failureIn({ ...base, run: 'r1' })).toEqual({
      key: 'instance-failed-line',
      args: ['x'],
      run: 'r1',
    })
  })

  test.each<[string, Record<string, unknown>]>([
    ['absent', base],
    ['an empty string', { ...base, run: '' }],
    ['a number', { ...base, run: 7 }],
    ['null', { ...base, run: null }],
    ['an object', { ...base, run: { id: 'r1' } }],
  ])(
    '67 SC.1: a run that is %s leaves the Failure with no run, the reason kept',
    (_l, value) => {
      const failure = failureIn(value)
      expect(failure, 'the reason is not voided').not.toBeNull()
      expect(failure!.key).toBe('instance-failed-line')
      expect(failure!.args).toEqual(['x'])
      expect('run' in failure!, 'no run member').toBe(false)
    },
  )
})

// ── 67 SC.2: the page's gate compares the run ────────────────────────────

test('67 SC.2: page: failed A r1, Start; a read failed A r1 settles nothing; a read failed A r2 settles at once with run-failed, the hidden reason and the line', async () => {
  const { bff, main } = await openClock(
    { instances: [failed('r1')] },
    '#/instances/default',
  )
  expect(main.querySelector('p.instance-failure')?.textContent).toBe(
    `Reason: ${LINE}`,
  )
  press(button(main, 'run-start'))
  await flush()
  const n = reads(bff)
  expect(main.querySelector('p.instance-failure'), 'hidden at click').toBeNull()
  bff.setInstances([failed('r1')])
  await advance(1000)
  expect(main.querySelector('p.instance-failure'), 'r1 stays hidden').toBeNull()
  expect(runStatus(main).textContent).toBe(en('run-starting'))
  expect(inactiveSet(main), 'verbs aria-disabled').toEqual([true, true, true])
  bff.setInstances([failed('r2')])
  await advance(1000)
  expect(runStatus(main).textContent, 'the status empties').toBe('')
  const alerts = within(main).getAllByRole('alert')
  expect(alerts, 'one alert').toHaveLength(1)
  expectAlert(alerts[0]!, 'llama-server did not start.', LINE)
  expect(main.querySelector('p.instance-failure')?.textContent).toBe(
    `Reason: ${LINE}`,
  )
  expect(reads(bff), 'at most 2 reads after the 204').toBeLessThanOrEqual(n + 2)
})

// ── 67 SC.3: the tile's gate compares the run ────────────────────────────

test('67 SC.3: tile: failed A r1, Start; a read failed A r1 settles nothing; a read failed A r2 shows the tile alert and p.tile-failure', async () => {
  const { bff, main } = await openClock(
    { instances: [failed('r1'), CODER] },
    '#/',
  )
  press(tileButton(tileOf(main, 'default'), 'run-start'))
  await flush()
  const n = reads(bff)
  bff.setInstances([failed('r1'), CODER])
  await advance(1000)
  const waiting = tileOf(main, 'default')
  expect(waiting.querySelector('p.tile-failure'), 'r1 stays hidden').toBeNull()
  expect(within(waiting).queryAllByRole('alert'), 'no alert').toHaveLength(0)
  bff.setInstances([failed('r2'), CODER])
  await advance(1000)
  const settled = tileOf(main, 'default')
  expect(settled.querySelector('p.tile-failure')?.textContent).toBe(
    `Reason: ${LINE}`,
  )
  const alerts = within(settled).getAllByRole('alert')
  expect(alerts, 'the tile alert').toHaveLength(1)
  expectAlert(alerts[0]!, 'llama-server did not start.', LINE)
  expect(reads(bff), 'at most 2 reads after the 204').toBeLessThanOrEqual(n + 2)
})

// ── 67 SC.4: with no run on either side the old rule stands ──────────────

describe('67 SC.4: fallback to the same-reason rule', () => {
  // [label, run at the click, run of every read]
  test.each<[string, string | undefined, string | undefined]>([
    ['no run on either', undefined, undefined],
    ['a run at the click, none in the reads', 'r1', undefined],
    ['no run at the click, one in the reads', undefined, 'r2'],
  ])(
    '67 SC.4: page, %s: failed with line A stays hidden and settles nothing until the deadline, which shows run-timeout and the line',
    async (_l, atClick, inReads) => {
      const { bff, main } = await openClock(
        { instances: [failed(atClick)] },
        '#/instances/default',
      )
      press(button(main, 'run-start'))
      await flush()
      bff.setInstances([failed(inReads)])
      await advance(1000)
      await advance(29_000)
      expect(main.querySelector('p.instance-failure'), 'hidden').toBeNull()
      expect(within(main).queryAllByRole('alert'), 'no alert').toHaveLength(0)
      expect(runStatus(main).textContent).toBe(en('run-starting'))
      await advance(30_000)
      expect(runStatus(main).textContent).toBe(en('run-timeout'))
      expect(main.querySelector('p.instance-failure')?.textContent).toBe(
        `Reason: ${LINE}`,
      )
    },
  )

  test.each<[string, string | undefined, string | undefined]>([
    ['no run on either', undefined, undefined],
    ['a run at the click, none in the reads', 'r1', undefined],
    ['no run at the click, one in the reads', undefined, 'r2'],
  ])(
    '67 SC.4: tile, %s: failed with line A stays hidden and settles nothing until the deadline, then the line shows',
    async (_l, atClick, inReads) => {
      const { bff, main } = await openClock(
        { instances: [failed(atClick), CODER] },
        '#/',
      )
      press(tileButton(tileOf(main, 'default'), 'run-start'))
      await flush()
      bff.setInstances([failed(inReads), CODER])
      await advance(30_000)
      const tile = tileOf(main, 'default')
      expect(tile.querySelector('p.tile-failure'), 'hidden').toBeNull()
      expect(within(tile).queryAllByRole('alert'), 'no alert').toHaveLength(0)
      await advance(30_000)
      expect(
        tileOf(main, 'default').querySelector('p.tile-failure')?.textContent,
      ).toBe(`Reason: ${LINE}`)
    },
  )

  test('67 SC.4: a different line settles at once whatever the runs say (the old rule)', async () => {
    const { bff, main } = await openClock(
      { instances: [failed(undefined)] },
      '#/instances/default',
    )
    press(button(main, 'run-start'))
    await flush()
    bff.setInstances([failed(undefined, OTHER)])
    await advance(1000)
    expect(main.querySelector('p.instance-failure')?.textContent).toBe(
      `Reason: ${OTHER}`,
    )
  })
})

// ── 67 SC.5: a Stop that ends Failed says so ─────────────────────────────

describe('67 SC.5: the outcome texts', () => {
  test('67 SC.5: page, Stop settling failed with a reason: run-stop-failed with the hidden reason, never run-failed', async () => {
    const { bff, main } = await openClock(
      { instances: [row('active')] },
      '#/instances/default',
    )
    press(button(main, 'run-stop'))
    await flush()
    bff.setInstances([failed('r1')])
    await advance(1000)
    const alerts = within(main).getAllByRole('alert')
    expect(alerts, 'one alert').toHaveLength(1)
    expectAlert(alerts[0]!, 'llama-server stopped with an error.', LINE)
    expect(alerts[0]!.textContent).not.toContain('did not start')
  })

  test('67 SC.5: tile, Stop settling failed with a reason: run-stop-failed with the hidden reason', async () => {
    const { bff, main } = await openClock(
      { instances: [row('active'), CODER] },
      '#/',
    )
    press(tileButton(tileOf(main, 'default'), 'run-stop'))
    await flush()
    bff.setInstances([failed('r1'), CODER])
    await advance(1000)
    const alerts = within(tileOf(main, 'default')).getAllByRole('alert')
    expect(alerts).toHaveLength(1)
    expectAlert(alerts[0]!, 'llama-server stopped with an error.', LINE)
  })

  test('67 SC.5: page, Stop settling failed with failure null: run-ended-failed with no hidden reason', async () => {
    const { bff, main } = await openClock(
      { instances: [row('active')] },
      '#/instances/default',
    )
    press(button(main, 'run-stop'))
    await flush()
    bff.setInstances([row('failed')])
    await advance(1000)
    const alerts = within(main).getAllByRole('alert')
    expect(alerts).toHaveLength(1)
    expect(alerts[0]!.textContent).toBe(en('run-ended-failed'))
    expect(alerts[0]!.querySelector('.visually-hidden')).toBeNull()
  })

  test('67 SC.5: page, Restart settling failed with a reason keeps run-failed (did not start)', async () => {
    const { bff, main } = await openClock(
      { instances: [row('active')] },
      '#/instances/default',
    )
    press(button(main, 'run-restart'))
    await flush()
    bff.setInstances([failed('r1')])
    await advance(1000)
    expectAlert(
      within(main).getAllByRole('alert')[0]!,
      'llama-server did not start.',
      LINE,
    )
  })
})

// ── 67 SC.6 and SC.7: the sheet, read as text ────────────────────────────

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const RULES = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  selectors: m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' ')),
  body: m[2]!,
}))

function bodiesOf(selector: string): string {
  return RULES.filter((r) => r.selectors.includes(selector))
    .map((r) => r.body)
    .join(';')
}

describe('67 SC.6: the reason sits with its state on the page', () => {
  test('67 SC.6: the state paragraph of a failed instance has the class instance-state', async () => {
    startAt('#/instances/default')
    fakeBff({ instances: [failed('r1')] })
    render(<App />)
    const main = await screen.findByRole('main')
    const reason = await waitFor(() => {
      const p = main.querySelector<HTMLElement>('p.instance-failure')
      expect(p, 'the reason line').not.toBeNull()
      return p!
    })
    const row = reason.previousElementSibling as HTMLElement
    expect(row.classList.contains('instance-state-row')).toBe(true)
    const state = row.querySelector<HTMLElement>('p.instance-state')!
    expect(state.textContent).toContain('State: Failed')
  })

  test('67 SC.6: .instance-state-row:has(+ .instance-failure) holds margin-bottom var(--space-1) (120 FU120.6)', () => {
    expect(bodiesOf('.instance-state-row:has(+ .instance-failure)')).toMatch(
      /margin-bottom\s*:\s*var\(--space-1\)/,
    )
  })

  test('67 SC.6: .instance-failure holds margin: 0 0 var(--space-3)', () => {
    expect(bodiesOf('.instance-failure')).toMatch(
      /margin\s*:\s*0\s+0\s+var\(--space-3\)\s*(;|$)/,
    )
  })
})

describe('67 SC.7: the tile cuts the reason after three lines', () => {
  test.each([
    ['display', /display\s*:\s*-webkit-box\s*(;|$)/],
    ['-webkit-box-orient', /-webkit-box-orient\s*:\s*vertical/],
    ['-webkit-line-clamp', /-webkit-line-clamp\s*:\s*3\s*(;|$)/],
    ['overflow', /overflow\s*:\s*hidden/],
  ])('67 SC.7: .tile-failure holds %s', (_name, pattern) => {
    expect(bodiesOf('.tile-failure')).toMatch(pattern)
  })

  test.each(['-webkit-box', '-webkit-line-clamp', 'overflow: hidden'])(
    '67 SC.7: .instance-failure holds no %s',
    (word) => {
      expect(bodiesOf('.instance-failure')).not.toContain(word)
    },
  )
})

// ── 67 SC.8: the strings ─────────────────────────────────────────────────

test('67 SC.8: run-failed reads "llama-server did not start." and run-stop-failed "llama-server stopped with an error."', () => {
  const s = strings as Record<string, string | undefined>
  expect(s['run-failed']).toBe('llama-server did not start.')
  expect(s['run-stop-failed']).toBe('llama-server stopped with an error.')
})

// ── BLs5e: the Overview tile's reason is in the body font ────────────────

describe('BLs5e', () => {
  test('BLs5e: the Overview tile of a failed instance shows its engine line with no mono element or class around it', async () => {
    startAt('#/')
    fakeBff({ instances: [failed('r1'), CODER] })
    render(<App />)
    const main = await screen.findByRole('main')
    const reason = await waitFor(() => {
      const p = tileOf(main, 'default').querySelector<HTMLElement>(
        'p.tile-failure',
      )
      expect(p, 'the tile reason line').not.toBeNull()
      return p!
    })
    expect(reason.textContent, 'the reason reads the line').toBe(
      `Reason: ${LINE}`,
    )
    expect(reason.classList.contains('mono'), 'no mono class on the tile').toBe(
      false,
    )
    expect(
      reason.querySelector('.mono'),
      'no mono element inside the tile reason',
    ).toBeNull()
  })

  test('BLs5e: the instance page still shows the engine line in span.mono', async () => {
    startAt('#/instances/default')
    fakeBff({ instances: [failed('r1')] })
    render(<App />)
    const main = await screen.findByRole('main')
    const reason = await waitFor(() => {
      const p = main.querySelector<HTMLElement>('p.instance-failure')
      expect(p, 'the instance reason line').not.toBeNull()
      return p!
    })
    expect(
      reason.querySelector('span.mono')?.textContent,
      'the engine line in span.mono on the page',
    ).toBe(LINE)
  })
})
