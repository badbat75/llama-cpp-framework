// Brief 127 (fe/briefs/127-engine-switching.md), slice GW10c: the gateway
// page's Models offered, GW10.19 to GW10.22 and GW10.26. The page runs on a
// fake clock installed after the sign-in, as GatewaySynopsisLive111b.test.tsx.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type Instance,
  type SettingsBody,
} from './test/bff.ts'
import { parts, rulesOf } from './test/css.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

type Inst = {
  id: string
  engine: string
  label: string | null
  port: number
  state: string
  health: string
  listed: boolean
  routed: boolean
  startable?: unknown
  switching?: unknown
}

const inst = (over: Partial<Inst> = {}): Inst => ({
  id: 'a1',
  engine: 'llama.cpp',
  label: 'Alpha',
  port: 23621,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  startable: false,
  switching: null,
  ...over,
})
/** A stopped instance the gateway lists. */
const off = (over: Partial<Inst> = {}): Inst =>
  inst({ state: 'inactive', health: 'unknown', routed: false, ...over })

type Model = { name: string; available: boolean; instances: Inst[] }
const model = (name: string, instances: Inst[], available = true): Model => ({
  name,
  available,
  instances,
})
const routes = (...models: Model[]) => ({
  paths: [{ path: '/v1', endpoints: ['/v1/models'], models }],
})

const sw = (phase: string, target: string, stopping: string[]) => ({
  phase,
  target,
  stopping,
})

/** The app's instance rows: the switch line takes its names from them, and
 * Zulu serves no model. As they are here, Zulu runs unmarked in Alpha's and
 * Bravo's group, so a request can start neither of the two. */
const ROWS: Instance[] = [
  ['a1', 'Alpha', 'inactive', true],
  ['b2', 'Bravo', 'inactive', true],
  ['z9', 'Zulu', 'active', false],
].map(([id, label, state, startOnRequest]) => ({
  id: id as string,
  engine: 'llama.cpp',
  state: state as string,
  label: label as string,
  bind: 'all',
  dynamicPort: false,
  urls: [],
  group: 'g1',
  startOnRequest: startOnRequest as boolean,
  switching: null,
}))

/** ROWS with some members of one row changed. */
const rowsWith = (id: string, over: Partial<Instance>) =>
  ROWS.map((r) => (r.id === id ? { ...r, ...over } : r))

const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

// ── Helpers ─────────────────────────────────────────────────────────────

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}

/** The page on the fake clock; the route answers `seq` in turn, the last one
 * again after. */
async function open(seq: unknown[], options: BffOptions = {}) {
  let i = 0
  const bff = fakeBff({
    settings: ON,
    instances: ROWS,
    gatewayRoutes: () => reply(200, seq[Math.min(i++, seq.length - 1)]),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
  navigate('#/settings/gateway')
  for (let n = 0; n < 10; n++) await settle()
  return bff
}

const section = () => document.querySelector('section#gateway-routes')!
const itemOf = (name: string): Element =>
  Array.from(section().querySelectorAll('ul.gateway-routes > li')).find(
    (li) => li.querySelector('.mono')?.textContent === name,
  )!
const word = (name: string) =>
  itemOf(name).querySelector('.gateway-routes-available')!.textContent
/** The reason of each instance line, by the instance's link text. */
const reasons = (name: string): Array<[string, string | null]> =>
  Array.from(itemOf(name).querySelectorAll('ul li')).map((li) => [
    li.querySelector('a')!.textContent ?? '',
    li.querySelector('span.gateway-routes-reason')?.textContent ?? null,
  ])
const said = () =>
  section().querySelector('#gateway-routes-status')!.textContent
const hint = () => section().querySelector('#gateway-routes-on-request-hint')

// ── GW10.19: a model's word ─────────────────────────────────────────────

test.each<[string, Model, string]>([
  [
    'not listed, though startable',
    model('m', [off({ startable: true })], false),
    'gateway-routes-unavailable',
  ],
  [
    'routed by one, another startable',
    model('m', [inst(), off({ id: 'b2', startable: true })]),
    'gateway-routes-available',
  ],
  [
    'none routed, one startable',
    model('m', [off({ startable: true })]),
    'gateway-routes-on-request',
  ],
  [
    'none routed, one in a switch',
    model('m', [off({ switching: sw('starting', 'a1', []) })]),
    'gateway-routes-on-request',
  ],
  ['blocked', model('m', [off()]), 'gateway-routes-unavailable'],
  [
    'started by hand, not ready',
    model('m', [inst({ routed: false, health: 'down' })]),
    'gateway-routes-unavailable',
  ],
])('GW10.19: %s', async (_, m, key) => {
  await open([routes(m)])
  expect(word('m')).toBe(en(key))
})

test('GW10.19: On request is drawn with a hollow circle in --success', async () => {
  await open([routes(model('m', [off({ startable: true })]))])
  expect(word('m')).toBe(en('gateway-routes-on-request'))
  const span = itemOf('m').querySelector('.gateway-routes-available')!
  const shape = span.querySelector('.shape')!
  expect(shape.getAttribute('aria-hidden')).toBe('true')
  for (const filled of ['shape-running', 'shape-changing', 'shape-failed'])
    expect(shape.classList.contains(filled)).toBe(false)
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const green = rulesOf(css).filter(
    (r) => !r.inAt && r.body.includes('var(--success)'),
  )
  expect(
    green.some((r) =>
      parts(r.selector).some(
        (p) => !p.includes('::') && (shape.matches(p) || span.matches(p)),
      ),
    ),
    'a --success rule reaching the shape or its word',
  ).toBe(true)
})

// ── GW10.20: an instance line ───────────────────────────────────────────

test.each<[string, Model, string | null]>([
  [
    'startable and stopped',
    model('m', [off({ startable: true })]),
    'gateway-routes-startable',
  ],
  [
    'startable and failed',
    model('m', [off({ state: 'failed', startable: true })]),
    'gateway-routes-startable',
  ],
  ['blocked and stopped', model('m', [off()]), 'gateway-routes-blocked'],
  [
    'blocked and failed',
    model('m', [off({ state: 'failed' })]),
    'gateway-routes-blocked',
  ],
  ['stopped, on a model not listed', model('m', [off()], false), null],
  [
    'running and not listed',
    model('m', [inst({ routed: false, listed: false })]),
    'gateway-routes-not-listed',
  ],
])('GW10.20: %s', async (_, m, key) => {
  await open([routes(m)])
  expect(reasons('m')).toEqual([
    ['Alpha', key === null ? null : en(key, 'Zulu')],
  ])
})

test('GW10.20: a model another instance routes leaves a stopped one without blocked', async () => {
  await open([
    routes(
      model('m', [inst(), off({ id: 'b2', label: 'Bravo' })]),
      // The positive control: with none routed it is blocked.
      model('n', [off({ id: 'b2', label: 'Bravo' })]),
    ),
  ])
  expect(reasons('n')).toEqual([
    ['Bravo', en('gateway-routes-blocked', 'Zulu')],
  ])
  expect(reasons('m')).toEqual([
    ['Alpha', null],
    ['Bravo', null],
  ])
})

test('GW10.20, GW10.17: the switch line is the one reason, over startable and over the health ones, its names from the instance list', async () => {
  const s = sw('waiting', 'b2', ['a1', 'z9'])
  const stop = sw('stopping', 'b2', ['gone'])
  await open([
    routes(
      model('m', [
        inst({ routed: false, health: 'unknown', switching: s }),
        off({ id: 'b2', label: 'Bravo', startable: true, switching: s }),
      ]),
      model('n', [inst({ switching: stop })]),
    ),
  ])
  expect(reasons('m')).toEqual([
    ['Alpha', en('switching-when-idle', 'Bravo')],
    ['Bravo', en('switching-waits', 'Alpha, Zulu')],
  ])
  expect(reasons('n')).toEqual([['Alpha', en('switching-stops', 'Bravo')]])
})

test('GW10.17: on the gateway page an unknown id is name-unread, and a phase with no line falls to the next reason', async () => {
  await open([
    routes(
      model('m', [
        off({
          startable: true,
          switching: sw('waiting', 'a1', ['gone']),
        }),
      ]),
      model('n', [off({ switching: sw('paused', 'b2', ['a1']) })]),
    ),
  ])
  expect(reasons('m')).toEqual([
    ['Alpha', en('switching-waits', en('name-unread'))],
  ])
  expect(reasons('n')).toEqual([
    ['Alpha', en('gateway-routes-blocked', 'Zulu')],
  ])
})

// GW10.20 as ruled on 2026-12-23: blocked is said from the instance rows.

const stopped = routes(model('m', [off()]))

test.each<[string, Instance[], string | null]>([
  [
    'an unmarked member of its group is starting',
    rowsWith('z9', { state: 'activating' }),
    'gateway-routes-blocked',
  ],
  [
    "the running member's mark was not read",
    rowsWith('z9', { startOnRequest: null }),
    null,
  ],
  ['no member of its group runs', rowsWith('z9', { state: 'inactive' }), null],
  [
    'the running unmarked one is in another group',
    rowsWith('z9', { group: 'g2' }),
    null,
  ],
  ['it has no group', rowsWith('a1', { group: null }), null],
  ['it has no mark', rowsWith('a1', { startOnRequest: false }), null],
])('GW10.20: a stopped instance when %s', async (_, rows, key) => {
  await open([stopped], { instances: rows })
  expect(reasons('m')).toEqual([
    ['Alpha', key === null ? null : en(key, 'Zulu')],
  ])
})

test.each<[string, Model[], string | null]>([
  [
    'serves a model, so a switch can stop it',
    [model('m', [off()]), model('n', [inst({ id: 'z9', label: 'Zulu' })])],
    null,
  ],
  [
    'serves no model, so nothing can stop it',
    [model('m', [off()])],
    'gateway-routes-blocked',
  ],
])('GW10.20: a marked running member of its group %s', async (_, ms, key) => {
  await open([routes(...ms)], {
    instances: rowsWith('z9', { startOnRequest: true }),
  })
  expect(reasons('m')).toEqual([
    ['Alpha', key === null ? null : en(key, 'Zulu')],
  ])
})

test('GW10.20: with the instance rows unreadable, no blocked line', async () => {
  await open([stopped], {
    instances: () => reply(503, { key: 'client-unavailable' }),
  })
  expect(reasons('m')).toEqual([['Alpha', null]])
})

test('GW10.20: of two on one model, a startable one does not make the other blocked', async () => {
  await open(
    [
      routes(
        model('m', [
          off({ startable: true }),
          off({ id: 'b2', label: 'Bravo' }),
        ]),
      ),
    ],
    {
      instances: rowsWith('b2', { group: null, startOnRequest: false }),
    },
  )
  expect(reasons('m')).toEqual([
    ['Alpha', en('gateway-routes-startable')],
    ['Bravo', null],
  ])
})

test('GW10.20: of several running unmarked members, blocked names the first in the list order', async () => {
  const [alpha, bravo, zulu] = ROWS
  const yankee = { ...zulu!, id: 'y8', label: 'Yankee', state: 'inactive' }
  const delta = { ...zulu!, id: 'd4', label: 'Delta' }
  await open([stopped], {
    instances: [alpha!, bravo!, yankee, zulu!, delta],
  })
  expect(reasons('m')).toEqual([
    ['Alpha', en('gateway-routes-blocked', 'Zulu')],
  ])
})

// GW10.20, the list not read or read again with a failure.

test.each([
  ['waiting', sw('waiting', 'b2', ['a1'])],
  ['stopping', sw('stopping', 'b2', ['a1'])],
  ['starting', sw('starting', 'a1', [])],
])(
  'GW10.20: before the first good read of the list a switch in the phase %s shows no line',
  async (_, s) => {
    const list = held()
    await open([routes(model('m', [off({ startable: true, switching: s })]))], {
      instances: (init?: RequestInit) => list.answer(init),
    })
    expect(reasons('m')).toEqual([['Alpha', en('gateway-routes-startable')]])
  },
)

test('GW10.20: a failed read of the list keeps the names and the blocked line of the last good one', async () => {
  const answer = routes(
    model('m', [off()]),
    model('n', [
      off({
        id: 'b2',
        label: 'Bravo',
        switching: sw('waiting', 'b2', ['z9']),
      }),
    ]),
  )
  const bff = await open([answer])
  const reads = () => bff.to('GET', '/api/instances').length
  const good: Array<Array<[string, string]>> = [
    [['Alpha', en('gateway-routes-blocked', 'Zulu')]],
    [['Bravo', en('switching-waits', 'Zulu')]],
  ]
  expect([reasons('m'), reasons('n')]).toEqual(good)
  const before = reads()
  bff.setInstances(() => reply(503, { key: 'client-unavailable' }))
  await step(5000)
  expect(reads(), 'the list was read again, and failed').toBeGreaterThan(before)
  expect([reasons('m'), reasons('n')]).toEqual(good)
})

// ── GW10.21: what is said ───────────────────────────────────────────────

test('GW10.21: a switch between Available and On request says nothing', async () => {
  await open([
    routes(model('m', [inst()])),
    routes(model('m', [off({ startable: true })])),
    routes(model('m', [off({ switching: sw('starting', 'a1', []) })])),
    routes(model('m', [inst()])),
  ])
  for (const key of [
    'gateway-routes-on-request',
    'gateway-routes-on-request',
    'gateway-routes-available',
  ]) {
    await step(5000)
    expect(word('m')).toBe(en(key))
    expect(said()).toBe('')
  }
})

test('GW10.21: a model that becomes blocked is no longer available, and one that can start again is', async () => {
  await open([
    routes(model('m', [off({ startable: true })])),
    routes(model('m', [off()])),
    routes(model('m', [off({ startable: true })])),
  ])
  await step(5000)
  expect(said()).toBe(en('gateway-routes-now-unavailable', 'm'))
  await step(5000)
  expect(said()).toBe(en('gateway-routes-now-available', 'm'))
})

// ── GW10.22: old answers ────────────────────────────────────────────────

const old = (over: Partial<Inst> = {}): Inst => {
  const i = off(over)
  delete i.startable
  delete i.switching
  return i
}

test('GW10.22: an answer with no startable is read by available and routed alone', async () => {
  await open([routes(model('m', [old()]), model('n', [old()], false))])
  expect(word('m')).toBe(en('gateway-routes-available'))
  expect(word('n')).toBe(en('gateway-routes-unavailable'))
  expect(reasons('m')).toEqual([['Alpha', null]])
})

test('GW10.22: with startable on some, an instance without it is not startable, and switching of another shape is none', async () => {
  await open([
    routes(
      model('m', [
        old({ switching: 'starting' }),
        off({ id: 'b2', label: 'Bravo', switching: { phase: 'starting' } }),
      ]),
    ),
  ])
  expect(word('m')).toBe(en('gateway-routes-unavailable'))
  expect(reasons('m')).toEqual([
    ['Alpha', en('gateway-routes-blocked', 'Zulu')],
    ['Bravo', en('gateway-routes-blocked', 'Zulu')],
  ])
})

// ── GW10.26: the way to it ──────────────────────────────────────────────

test('GW10.26: with an instance listed, one muted paragraph right after the intro, no link and not live, whatever the marks', async () => {
  await open([routes(model('m', [inst()]))])
  const p = hint()!
  expect(p, 'the hint').not.toBeNull()
  expect(p.tagName).toBe('P')
  expect(p.classList.contains('muted')).toBe(true)
  expect(p.textContent).toBe(en('gateway-routes-on-request-hint'))
  expect(section().querySelector('p.intro')!.nextElementSibling).toBe(p)
  expect(p.querySelector('a')).toBeNull()
  expect(p.closest('[aria-live], [role="status"], [role="alert"]')).toBeNull()
})

test.each([
  ['no path', { paths: [] }],
  ['no model', routes()],
  ['a model with no instance', routes(model('m', [], false))],
])(
  'GW10.26: no hint with %s, and one once an instance is listed',
  async (_, a) => {
    await open([a, routes(model('m', [inst()]))])
    expect(hint()).toBeNull()
    await step(5000)
    expect(hint()).not.toBeNull()
  },
)

test.each([
  ['off', { installed: true, enabled: false, state: 'inactive' }],
  ['starting', { installed: true, enabled: true, state: 'activating' }],
])('GW10.26: no hint with the gateway %s', async (_, gateway) => {
  await open([routes(model('m', [inst()]))], {
    settings: { ...SETTINGS, gateway },
  })
  expect(section().querySelector('#gateway-routes-message')).not.toBeNull()
  expect(hint()).toBeNull()
})
