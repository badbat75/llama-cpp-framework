// Brief 127 (fe/briefs/127-engine-switching.md), slice GW10c: the Overview's
// tiles and the instance page's switch line, GW10.16 to GW10.18. The gateway
// page's part is in GatewaySwitching10c.test.tsx.
import {
  act,
  cleanup,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  startAt,
  type Instance,
} from './test/bff.ts'

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

function row(over: Partial<Instance> & { id: string }): Instance {
  return {
    engine: 'llama.cpp',
    state: 'inactive',
    bind: 'all',
    dynamicPort: false,
    urls: [],
    group: null,
    startOnRequest: false,
    switching: null,
    ...over,
  }
}

const A = row({ id: 'a1', label: 'Alpha', state: 'active' })
const B = row({ id: 'b2', label: 'Bravo' })
const C = row({ id: 'c3', label: 'Charlie' })

const sw = (
  phase: string,
  target = 'b2',
  stopping: string[] = ['a1', 'c3'],
) => ({ phase, target, stopping })

// ── Helpers ─────────────────────────────────────────────────────────────

const tileOf = (id: string) =>
  document
    .querySelector(`a.tile-id[href="#/instances/${id}"]`)
    ?.closest('li') ?? null

async function overview(rows: Instance[]) {
  startAt('#/')
  const bff = fakeBff({ instances: rows })
  render(<App />)
  await waitFor(() => expect(tileOf(rows[0]!.id)).not.toBeNull())
  await quiet(bff)
}

async function page(id: string, rows: Instance[]) {
  startAt(`#/instances/${id}`)
  const bff = fakeBff({ instances: rows })
  render(<App />)
  await waitFor(() =>
    expect(document.querySelector('p.instance-state')).not.toBeNull(),
  )
  await quiet(bff)
  return screen.getByRole('main')
}

function facts(id: string): Array<[string, string]> {
  return Array.from(tileOf(id)!.querySelectorAll('dl.tile-facts > div')).map(
    (d) => [
      d.querySelector('dt')!.textContent ?? '',
      d.querySelector('dd')!.textContent ?? '',
    ],
  )
}

const lines = (within: Element) =>
  Array.from(within.querySelectorAll('.switching')).map((p) => p.textContent)

// ── GW10.16: the tile ───────────────────────────────────────────────────

test('GW10.16: after Start at boot, a marked tile says Start on request On and Takes turns with the alternatives in list order', async () => {
  await overview([
    { ...B, startOnRequest: true, group: 'g1', boot: false },
    { ...C, group: 'g1' },
    { ...A, group: 'g1' },
  ])
  expect(facts('b2')).toEqual([
    [en('boot-label'), en('instances-boot-off')],
    [en('on-request-start-label'), en('instances-boot-on')],
    [en('on-request-turns-label'), 'Charlie, Alpha'],
  ])
})

test('GW10.16: the mark has no row unless true, and turns none without an alternative', async () => {
  await overview([
    { ...A, startOnRequest: null, group: 'alone', boot: true },
    { ...B, boot: true },
    { ...C, startOnRequest: true },
  ])
  // The positive control: a marked tile with no other fact still has its list.
  expect(facts('c3')).toEqual([
    [en('on-request-start-label'), en('instances-boot-on')],
  ])
  for (const id of ['a1', 'b2'])
    expect(facts(id)).toEqual([[en('boot-label'), en('instances-boot-on')]])
})

// ── GW10.17: the switch line ────────────────────────────────────────────

test.each([
  ['waiting', en('switching-waits', 'Alpha, Charlie')],
  ['stopping', en('switching-waits', 'Alpha, Charlie')],
  ['starting', en('switching-starting')],
  ['paused', null],
])('GW10.17: the target in the phase %s', async (phase, text) => {
  const s = sw(phase, 'b2', phase === 'starting' ? [] : ['a1', 'c3'])
  await overview([A, { ...B, switching: s }, C])
  expect(lines(tileOf('b2')!)).toEqual(text === null ? [] : [text])
})

test.each([
  ['waiting', en('switching-when-idle', 'Bravo')],
  ['stopping', en('switching-stops', 'Bravo')],
  ['starting', null],
  ['paused', null],
])('GW10.17: an instance of stopping in the phase %s', async (phase, text) => {
  const s = sw(phase, 'b2', ['a1'])
  await overview([
    { ...A, switching: s },
    { ...B, switching: s },
  ])
  // The positive control: the target has its line whenever the phase is known.
  if (phase !== 'paused') expect(lines(tileOf('b2')!)).toHaveLength(1)
  expect(lines(tileOf('a1')!)).toEqual(text === null ? [] : [text])
})

test('GW10.17: an id with no row in the list reads as name-unread', async () => {
  await overview([
    { ...A, switching: sw('stopping', 'gone', ['a1']) },
    { ...B, switching: sw('waiting', 'b2', ['gone']) },
  ])
  expect(lines(tileOf('a1')!)).toEqual([
    en('switching-stops', en('name-unread')),
  ])
  expect(lines(tileOf('b2')!)).toEqual([
    en('switching-waits', en('name-unread')),
  ])
})

test('GW10.22: switching of another shape on a row is no line', async () => {
  await overview([
    { ...A, switching: 'stopping' },
    { ...B, switching: { phase: 'stopping' } },
    { ...C, switching: sw('starting', 'c3', []) },
  ])
  expect(lines(tileOf('c3')!)).toEqual([en('switching-starting')])
  expect(lines(tileOf('a1')!)).toEqual([])
  expect(lines(tileOf('b2')!)).toEqual([])
})

test('GW10.17, GW10.18: on the tile the line is right under the head row, plain and not announced, and the badge and the verbs follow the state', async () => {
  const s = sw('stopping', 'b2', ['a1'])
  await overview([
    { ...A, switching: s },
    { ...B, switching: s },
  ])
  const tile = tileOf('a1')!
  const p = tile.querySelector('p.switching')!
  expect(p, 'p.switching').not.toBeNull()
  expect(p.previousElementSibling).toBe(tile.querySelector('.tile-head'))
  expect(p.querySelector('svg')).toBeNull()
  expect(p.classList.contains('muted')).toBe(false)
  expect(p.closest('[aria-live], [role="status"], [role="alert"]')).toBeNull()
  expect(tile.querySelector('.badge')!.textContent).toBe(
    en('instance-state-active'),
  )
  // The verb's name carries the instance's, out of sight (23 A1.3).
  const stop = within(tile as HTMLElement).getByRole('button', {
    name: `${en('run-stop')} Alpha`,
  })
  expect(stop.getAttribute('aria-disabled')).not.toBe('true')
})

test('GW10.17, GW10.18: on the instance page the line is right under the state row, not announced', async () => {
  const s = sw('waiting', 'b2', ['a1'])
  const main = await page('a1', [
    { ...A, switching: s },
    { ...B, switching: s },
  ])
  expect(lines(main)).toEqual([en('switching-when-idle', 'Bravo')])
  const p = main.querySelector('p.switching')!
  expect(p.previousElementSibling).toBe(
    main.querySelector('.instance-show-log')!.parentElement,
  )
  expect(p.closest('[aria-live], [role="status"], [role="alert"]')).toBeNull()
})

test("GW10.17: on a failed target's page the line comes after the failure's reason", async () => {
  const main = await page('b2', [
    { ...A, switching: sw('waiting', 'b2', ['a1']) },
    {
      ...B,
      state: 'failed',
      switching: sw('waiting', 'b2', ['a1']),
      ...{ failure: { key: 'instance-failed-timeout', args: [] } },
    } as Instance,
  ])
  expect(lines(main)).toEqual([en('switching-waits', 'Alpha')])
  const failure = main.querySelector('p.instance-failure')
  expect(failure, 'the failure reason').not.toBeNull()
  expect(failure!.nextElementSibling).toBe(main.querySelector('p.switching'))
})

test("GW10.17: on a failed tile the line comes after the failure's reason", async () => {
  const s = sw('waiting', 'b2', ['a1'])
  await overview([
    { ...A, switching: s },
    {
      ...B,
      state: 'failed',
      switching: s,
      ...{ failure: { key: 'instance-failed-timeout', args: [] } },
    } as Instance,
  ])
  const tile = tileOf('b2')!
  const failure = tile.querySelector('p.tile-failure')
  expect(failure, 'the failure reason').not.toBeNull()
  expect(failure!.nextElementSibling).toBe(tile.querySelector('p.switching'))
})

// ── GW10.16: the Overview re-reads while a switch is on ─────────────────

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
    for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

/** The Overview on a fake clock, with what counts its reads of the list. */
async function clocked(rows: Instance[]) {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  startAt('#/')
  const bff = fakeBff({ instances: rows })
  render(<App />)
  await advance(0)
  expect(tileOf(rows[0]!.id)).not.toBeNull()
  return { bff, reads: () => bff.to('GET', '/api/instances').length }
}

const SWITCHING: Instance[] = [
  { ...A, switching: sw('stopping', 'b2', ['a1']) },
  { ...B, switching: sw('stopping', 'b2', ['a1']) },
]

function showTab(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

test('GW10.16: while a switch is listed the Overview reads every second, and every 5 s from the first good read with none', async () => {
  const { bff, reads } = await clocked(SWITCHING)
  const first = reads()
  await advance(1000)
  expect(reads()).toBe(first + 1)
  await advance(1000)
  expect(reads()).toBe(first + 2)
  // A failed read says nothing about the switch: the reads go on.
  bff.setInstances(() => reply(503, { key: 'client-unavailable' }))
  await advance(1000)
  await advance(1000)
  expect(reads()).toBe(first + 4)
  expect(lines(tileOf('a1')!)).toHaveLength(1)
  bff.setInstances([A, B])
  await advance(1000)
  expect(reads()).toBe(first + 5)
  expect(lines(tileOf('a1')!)).toEqual([])
  // 131 UL131.8: the switch over, the Overview reads every 5 s.
  for (let i = 0; i < 4; i++) await advance(5000)
  expect(reads()).toBe(first + 9)
})

test('GW10.16: a hidden page sends no read of the switch, and reads again when shown', async () => {
  const { reads } = await clocked(SWITCHING)
  const first = reads()
  await advance(1000)
  expect(reads(), 'the poll is on').toBe(first + 1)
  showTab('hidden')
  await advance(10_000)
  expect(reads()).toBe(first + 1)
  showTab('visible')
  await advance(1000)
  expect(reads()).toBeGreaterThan(first + 1)
})

test('GW10.16: leaving the Overview ends the reads of the switch', async () => {
  const { reads } = await clocked(SWITCHING)
  const first = reads()
  await advance(1000)
  expect(reads(), 'the poll is on').toBe(first + 1)
  navigate('#/about')
  await advance(0)
  const left = reads()
  await advance(10_000)
  expect(reads()).toBe(left)
})
