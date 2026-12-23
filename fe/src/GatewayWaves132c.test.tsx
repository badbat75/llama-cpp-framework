// fe/src/GatewayWaves132c.test.tsx
// Brief 132 (fe/briefs/132-gateway-live-traffic.md), slice LT4c: the waves on
// the lines of the traffic tree, their direction, the working ring and the
// Animation switch. The clock is faked and the animation frames are the
// test's own: a frame runs only when `run` runs it. jsdom draws no boxes, so
// the nodes and rows are given theirs.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  arrowheads,
  linePoints,
  rowLine,
  wave,
  type Box,
  type Direction,
} from './gatewayLines.ts'
import { Motion } from './gatewayMotion.ts'
import {
  en,
  fakeBff,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type SettingsBody,
} from './test/bff.ts'
import { declOf, rulesOf } from './test/css.ts'
import { fakeStream, trafficEvent } from './test/stream.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  vi.restoreAllMocks()
  Reflect.deleteProperty(document, 'visibilityState')
  Reflect.deleteProperty(SVGElement.prototype, 'getTotalLength')
  Reflect.deleteProperty(SVGElement.prototype, 'getPointAtLength')
  localStorage.clear()
  startAt('')
})

// ── The paths of a wave ─────────────────────────────────────────────────

type P = { x: number; y: number }

/** The points of a `d` of M and L commands. */
const pointsOf = (d: string): P[] =>
  [...d.matchAll(/[ML]\s*(-?[\d.]+)[ ,]+(-?[\d.]+)/g)].map((m) => ({
    x: Number(m[1]),
    y: Number(m[2]),
  }))

/** The y at `x` of a wave along a horizontal stretch of line. */
function yAt(d: string, x: number): number {
  const p = pointsOf(d)
  for (let i = 1; i < p.length; i++) {
    const a = p[i - 1]!
    const b = p[i]!
    if (a.x !== b.x && (a.x - x) * (b.x - x) <= 0)
      return a.y + ((b.y - a.y) * (x - a.x)) / (b.x - a.x)
  }
  throw new Error(`the wave does not reach x ${x}: ${d.slice(0, 80)}`)
}

const lengthOf = (d: string) =>
  pointsOf(d)
    .slice(1)
    .reduce((sum, b, i) => {
      const a = pointsOf(d)[i]!
      return sum + Math.hypot(b.x - a.x, b.y - a.y)
    }, 0)

/** The triangles of a heads' `d`, each with the way it points. */
const triangles = (d: string) =>
  d
    .split(/[Zz]/)
    .map(pointsOf)
    .filter((t) => t.length === 3)
    .map(([tip, a, b]) => ({
      tip: tip!,
      dx: tip!.x - (a!.x + b!.x) / 2,
      dy: tip!.y - (a!.y + b!.y) / 2,
      x: (tip!.x + a!.x + b!.x) / 3,
      y: (tip!.y + a!.y + b!.y) / 3,
    }))

const STRAIGHT = 'M0 100L400 100'
const straight = (dir: Direction, time: number) =>
  wave(linePoints(STRAIGHT), dir, time)
const XS = Array.from({ length: 61 }, (_, i) => 60 + i * 4)
/** The worst difference of two waves shifted against each other. */
const apart = (a: string, b: string, shift: number) =>
  Math.max(...XS.map((x) => Math.abs(yAt(a, x) - yAt(b, x - shift))))

// ── LT132.24: the wave, the pure function ───────────────────────────────

test.each<Direction>(['in', 'out'])(
  '132 LT132.24: %s: the same time gives the same d, over the whole line',
  (dir) => {
    const d = straight(dir, 500)
    expect(d, 'a wave').toMatch(/^M/)
    expect(straight(dir, 500)).toBe(d)
    const xs = pointsOf(d).map((p) => p.x)
    expect(Math.min(...xs)).toBeLessThan(3)
    expect(Math.max(...xs)).toBeGreaterThan(397)
  },
)

test.each<[Direction, number]>([
  ['in', 1],
  ['out', -1],
])(
  '132 LT132.24: %s: the phase moves 70 px a second, in towards the engine, out towards the clients',
  (dir, sign) => {
    const before = straight(dir, 1000)
    const after = straight(dir, 1000 + 6000 / 70)
    expect(apart(after, before, sign * 6), 'moved 6 px its way').toBeLessThan(
      0.7,
    )
    expect(
      apart(after, before, -sign * 6),
      'not the other way',
    ).toBeGreaterThan(2)
  },
)

test('132 LT132.24: a sine of 24 px length and 3.6 px height, in one lane 5.5 px to a side of the line for in and the other for out', () => {
  const sides = (['in', 'out'] as const).map((dir) => {
    const d = straight(dir, 0)
    const ys = XS.map((x) => yAt(d, x) - 100)
    const side = Math.sign(ys[0]!)
    const off = ys.map((y) => y * side)
    expect(Math.min(...off), 'inside the lane').toBeGreaterThan(5.5 - 3.6 - 0.3)
    expect(Math.max(...off), 'inside the lane').toBeLessThan(5.5 + 3.6 + 0.3)
    expect(Math.min(...off)).toBeLessThan(5.5 - 3)
    expect(Math.max(...off)).toBeGreaterThan(5.5 + 3)
    expect(apart(d, d, 24), 'a length of 24 px').toBeLessThan(0.7)
    expect(apart(d, d, 12), 'not of 12').toBeGreaterThan(3)
    return side
  })
  expect(sides[0], 'opposite sides').toBe(-sides[1]!)
})

test('132 LT132.24: the wave flattens into its lane over the last 10 px of each end', () => {
  for (const t of [0, 90, 170, 250]) {
    const d = straight('in', t)
    for (const x of [0.5, 399.5])
      expect(Math.abs(Math.abs(yAt(d, x) - 100) - 5.5)).toBeLessThan(0.7)
  }
})

test('132 LT132.24: a stretch is only that much of the line, in the same lane', () => {
  const points = linePoints(STRAIGHT)
  const d = wave(points, 'in', 0, { from: 100, to: 180 })
  const xs = pointsOf(d).map((p) => p.x)
  expect(xs.length).toBeGreaterThan(5)
  expect(Math.min(...xs)).toBeGreaterThanOrEqual(96)
  expect(Math.max(...xs)).toBeLessThanOrEqual(184)
  expect(Math.max(...xs) - Math.min(...xs)).toBeGreaterThan(70)
  const side = Math.sign(yAt(straight('in', 0), 60) - 100)
  for (const p of pointsOf(d)) expect((p.y - 100) * side).toBeGreaterThan(-0.5)
})

/** The distance of a point from the segments of a line of M, V, H, L, Q. */
function distance(line: string, p: P): number {
  const at: P[] = []
  let from = { x: 0, y: 0 }
  for (const m of line.matchAll(/([MVHLQ])([^MVHLQ]*)/g)) {
    const n = m[2]!.trim().split(/[ ,]+/).map(Number)
    const [c, to] =
      m[1] === 'V'
        ? [null, { x: from.x, y: n[0]! }]
        : m[1] === 'H'
          ? [null, { x: n[0]!, y: from.y }]
          : m[1] === 'Q'
            ? [
                { x: n[0]!, y: n[1]! },
                { x: n[2]!, y: n[3]! },
              ]
            : [null, { x: n[0]!, y: n[1]! }]
    if (m[1] !== 'M')
      for (let t = 0; t <= 1; t += 0.002) {
        const u = 1 - t
        const q = c ?? { x: (from.x + to.x) / 2, y: (from.y + to.y) / 2 }
        at.push({
          x: u * u * from.x + 2 * u * t * q.x + t * t * to.x,
          y: u * u * from.y + 2 * u * t * q.y + t * t * to.y,
        })
      }
    from = to
  }
  return Math.min(...at.map((q) => Math.hypot(q.x - p.x, q.y - p.y)))
}

const box = (x: number, y: number, width: number, height: number): Box => ({
  x,
  y,
  width,
  height,
})

test('132 LT132.24, LT132.29: the points come from the line’s own stretches and corners: along a tree line with its corners, no point leaves its lane', () => {
  const line = rowLine(
    box(0, 0, 100, 40),
    box(76, 200, 160, 40),
    box(500, 340, 300, 64),
  )
  for (const dir of ['in', 'out'] as const) {
    const p = pointsOf(wave(linePoints(line), dir, 0))
    expect(p.length, 'the whole line').toBeGreaterThan(100)
    for (const one of p) {
      const d = distance(line, one)
      expect(d, `${one.x} ${one.y}`).toBeGreaterThan(1)
      expect(d, `${one.x} ${one.y}`).toBeLessThan(10)
    }
    const xs = p.map((q) => q.x)
    expect(Math.max(...xs), 'reaches the row').toBeGreaterThan(495)
    expect(Math.min(...p.map((q) => q.y)), 'from the top').toBeLessThan(50)
  }
})

test.each<[Direction, number]>([
  ['in', 1],
  ['out', -1],
])(
  '132 LT132.24: %s: filled arrowheads, each 96 px along the line, pointing the way the wave goes',
  (dir, sign) => {
    const t = triangles(arrowheads(linePoints('M0 100L600 100'), dir))
    expect(t.length).toBeGreaterThanOrEqual(5)
    for (const one of t) {
      expect(one.dx * sign, 'the tip leads').toBeGreaterThan(5)
      const side = Math.sign(yAt(straight(dir, 0), 60) - 100)
      expect((one.y - 100) * side, 'in its lane').toBeGreaterThan(3)
    }
    const xs = t.map((one) => one.x).sort((a, b) => a - b)
    // In has one more at the engine's end, which may stand closer.
    const gaps = xs.slice(1).map((x, i) => x - xs[i]!)
    expect(
      gaps.filter((g) => Math.abs(g - 96) < 4).length,
    ).toBeGreaterThanOrEqual(gaps.length - 1)
    expect(gaps.filter((g) => g > 100)).toEqual([])
  },
)

test('132 LT132.24: no arrowhead on a corner: on a line full of corners every head lies along a straight stretch', () => {
  let d = 'M0 0'
  let x = 0
  let y = 0
  for (let i = 0; i < 12; i++) {
    d += `H${x + 40}Q${x + 52} ${y} ${x + 52} ${y + 12}V${y + 52}Q${x + 52} ${y + 64} ${x + 64} ${y + 64}`
    x += 64
    y += 64
  }
  for (const dir of ['in', 'out'] as const) {
    const t = triangles(arrowheads(linePoints(d), dir))
    expect(t.length).toBeGreaterThan(3)
    for (const one of t)
      expect(
        Math.min(Math.abs(one.dx), Math.abs(one.dy)),
        `the head at ${one.x} ${one.y} is along an axis`,
      ).toBeLessThan(1.5)
  }
})

// ── The page: fixtures ──────────────────────────────────────────────────

const CHAT = '/v1/chat/completions'
const RESPONSES = '/v1/responses'
const SWIFT = 'Swift-Qwen4-35B-A3B-Q8_K_XL'
const S = '0f902a3d'
type Obj = Record<string, unknown>

const inst = (over: Obj = {}): Obj => ({
  id: S,
  engine: 'strata',
  label: null,
  port: 23622,
  state: 'active',
  health: 'up',
  listed: true,
  routed: true,
  startable: false,
  switching: null,
  endpoints: [CHAT, RESPONSES],
  service: `strata@${S}`,
  ...over,
})
const BODY = {
  paths: [
    {
      path: '/v1',
      endpoints: [CHAT, RESPONSES],
      answeredByGateway: [],
      models: [{ name: SWIFT, available: true, instances: [inst()] }],
    },
  ],
}
const row = (over: Obj = {}): Obj => ({
  path: CHAT,
  model: SWIFT,
  engine: 'strata',
  id: S,
  queued: 0,
  receiving: 0,
  held: 0,
  reading: 0,
  working: 0,
  answering: 0,
  sent: 0,
  answered: 0,
  ...over,
})
const frame = (...traffic: Obj[]) => ({ traffic, engines: [] })
const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

// The boxes: the chat path's node and its row, then the responses path's.
const CHAT_NODE = { x: 76, y: 200, mid: 220 }
const CHAT_ROW = { x: 500, y: 260, mid: 292 }
const OTHER_ROW = { mid: 592 }

/** How far the rows have moved down since the page was drawn. */
let moved = 0

function boxes() {
  moved = 0
  vi.spyOn(Element.prototype, 'getBoundingClientRect').mockImplementation(
    function (this: Element) {
      let b = { x: 0, y: 0, width: 0, height: 0 }
      const path = this.closest('.gateway-path')
      const nth = path
        ? Array.from(path.parentElement!.children)
            .filter((e) => e.matches('.gateway-path'))
            .indexOf(path)
        : 0
      if (this.matches('li.gateway-leaf')) {
        const i = Array.from(this.parentElement!.children).indexOf(this)
        const y = 260 + 300 * nth + 80 * i + moved
        b = { x: CHAT_ROW.x, y, width: 300, height: 64 }
      } else if (path && this.matches('.gateway-node'))
        b = { x: 76, y: 200 + 300 * nth, width: 160, height: 40 }
      else if (this.matches('.gateway-tree > .gateway-node'))
        b = { x: 0, y: 0, width: 100, height: 40 }
      return {
        ...b,
        top: b.y,
        left: b.x,
        right: b.x + b.width,
        bottom: b.y + b.height,
        toJSON: () => b,
      } as DOMRect
    },
  )
}

// ── The page: frames, clock and system ──────────────────────────────────

let pending = new Map<number, FrameRequestCallback>()
let asked = 0

function manualFrames() {
  pending = new Map()
  asked = 0
  let last = 0
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => {
    asked++
    pending.set(++last, cb)
    return last
  })
  vi.stubGlobal('cancelAnimationFrame', (id: number) => void pending.delete(id))
}

/** A `matchMedia` whose reduced-motion answer the test turns. */
function system(reduce: boolean) {
  const listeners = new Set<(e: MediaQueryListEvent) => void>()
  let now = reduce
  const listOf = (query: string) => ({
    media: query,
    get matches() {
      return /prefers-reduced-motion:\s*reduce/.test(query) && now
    },
    addEventListener: (_: string, f: (e: MediaQueryListEvent) => void) => {
      if (query.includes('reduced-motion')) listeners.add(f)
    },
    removeEventListener: (_: string, f: (e: MediaQueryListEvent) => void) =>
      void listeners.delete(f),
    addListener: (f: (e: MediaQueryListEvent) => void) => {
      if (query.includes('reduced-motion')) listeners.add(f)
    },
    removeListener: (f: (e: MediaQueryListEvent) => void) =>
      void listeners.delete(f),
  })
  vi.stubGlobal('matchMedia', listOf)
  return (next: boolean) => {
    now = next
    act(() => {
      for (const f of listeners)
        f({
          matches: next,
          media: '(prefers-reduced-motion: reduce)',
        } as MediaQueryListEvent)
    })
  }
}

async function settle() {
  for (let i = 0; i < 3; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

/** Moves the clock on in steps of 50 ms, running the frames asked for. */
async function run(ms: number) {
  for (let left = ms; left > 0; left -= 50) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(50)
      const due = [...pending.values()]
      pending.clear()
      for (const cb of due) cb(performance.now())
    })
    await settle()
  }
}

async function open(routes: () => unknown = () => BODY) {
  const streams: ReturnType<typeof fakeStream>[] = []
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: () => reply(200, routes()),
    gatewayTraffic: (init) => {
      const s = fakeStream()
      streams.push(s)
      return s.respond(init)
    },
  })
  boxes()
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
      'performance',
    ],
  })
  manualFrames()
  navigate('#/settings/gateway')
  for (let n = 0; n < 5; n++) await settle()
  const stream = () => {
    expect(streams.length, 'the traffic stream was opened').toBeGreaterThan(0)
    return streams.at(-1)!
  }
  const send = async (...traffic: Obj[]) => {
    stream().send(trafficEvent(frame(...traffic)))
    await settle()
  }
  return { send, stream }
}

const section = () =>
  document.querySelector<HTMLElement>('section#gateway-routes')!
const all = (selector: string, el: Element = section()) =>
  Array.from(el.querySelectorAll<HTMLElement>(selector))
const board = () => section().querySelector<HTMLElement>('.gateway-board')!
const drawn = (kind: 'wave' | 'head', dir: Direction) =>
  all(`path.gateway-${kind}[data-direction="${dir}"]`).filter((p) =>
    (p.getAttribute('d') ?? '').startsWith('M'),
  )
const waves = (dir: Direction) =>
  drawn('wave', dir).map((p) => p.getAttribute('d')!)
const lit = () => [...waves('in'), ...waves('out')]
/** Where a whole wave ends on the engine's side. */
function end(d: string) {
  return pointsOf(d).reduce((a, b) => (b.x > a.x ? b : a))
}
/** How far along the tree's line a stretch is: down and right both grow. */
const along = (d: string) =>
  pointsOf(d).reduce((sum, p) => sum + p.x + p.y, 0) / pointsOf(d).length
const toggle = () => {
  const el = section().querySelector<HTMLInputElement>(
    '#gateway-traffic-animation',
  )
  expect(el, '#gateway-traffic-animation').not.toBeNull()
  return el!
}
async function click(el: HTMLElement) {
  fireEvent.click(el)
  await settle()
}

// ── LT132.25: which lines ───────────────────────────────────────────────

test('132 LT132.25: reading lights the in wave from the clients to the row, its heads pointing at the engine; no out', async () => {
  const { send } = await open()
  await send(row({ reading: 1 }))
  await run(100)
  expect(waves('in')).toHaveLength(1)
  expect(waves('out')).toEqual([])
  const e = end(waves('in')[0]!)
  expect(Math.abs(e.x - CHAT_ROW.x)).toBeLessThan(3)
  expect(Math.abs(e.y - CHAT_ROW.mid)).toBeLessThan(10)
  expect(Math.min(...pointsOf(waves('in')[0]!).map((p) => p.y))).toBeLessThan(
    50,
  )
  const heads = drawn('head', 'in').flatMap((h) =>
    triangles(h.getAttribute('d')!),
  )
  const last = heads.filter((t) => t.x > 320 && Math.abs(t.y - 292) < 12)
  expect(last.length).toBeGreaterThan(0)
  for (const t of last) expect(t.dx).toBeGreaterThan(5)
  expect(drawn('head', 'out')).toEqual([])
})

test('132 LT132.25: answering lights the out wave on the row’s line, its heads pointing back to the clients; no in', async () => {
  const { send } = await open()
  await send(row({ answering: 1 }))
  await run(100)
  expect(waves('out')).toHaveLength(1)
  expect(waves('in')).toEqual([])
  expect(Math.abs(end(waves('out')[0]!).x - CHAT_ROW.x)).toBeLessThan(3)
  const last = drawn('head', 'out')
    .flatMap((h) => triangles(h.getAttribute('d')!))
    .filter((t) => t.x > 320 && Math.abs(t.y - 292) < 12)
  expect(last.length).toBeGreaterThan(0)
  for (const t of last) expect(t.dx).toBeLessThan(-5)
  expect(drawn('head', 'in')).toEqual([])
})

test('132 LT132.24, LT132.25: in and out together: both lanes of the line, one each side', async () => {
  const { send } = await open()
  await send(row({ reading: 1, answering: 1 }))
  await run(100)
  expect(waves('in')).toHaveLength(1)
  expect(waves('out')).toHaveLength(1)
  const a = yAt(waves('in')[0]!, 400) - CHAT_ROW.mid
  const b = yAt(waves('out')[0]!, 400) - CHAT_ROW.mid
  expect(Math.sign(a)).toBe(-Math.sign(b))
})

test.each<[Direction, string, number]>([
  ['in', 'reading', 1],
  ['out', 'answering', -1],
])(
  '132 LT132.24: on the page the %s wave moves from frame to frame, its own way',
  async (dir, count, sign) => {
    const { send } = await open()
    await send(row({ [count]: 1 }))
    await run(100)
    const before = waves(dir)[0]!
    await run(50)
    const after = waves(dir)[0]!
    const worst = (shift: number) =>
      Math.max(
        ...[340, 360, 380, 400, 420, 440].map((x) =>
          Math.abs(yAt(after, x) - yAt(before, x - shift)),
        ),
      )
    expect(worst(sign * 3.5)).toBeLessThan(0.8)
    expect(worst(-sign * 3.5)).toBeGreaterThan(2)
  },
)

test('132 LT132.25: receiving lights the in wave to the path’s node, no further', async () => {
  const { send } = await open()
  await send(row({ model: null, engine: null, id: null, receiving: 1 }))
  await run(100)
  expect(waves('in')).toHaveLength(1)
  const e = end(waves('in')[0]!)
  expect(Math.abs(e.x - CHAT_NODE.x)).toBeLessThan(3)
  expect(Math.abs(e.y - CHAT_NODE.mid)).toBeLessThan(10)
  expect(waves('out')).toEqual([])
})

test.each<[string, Obj]>([
  ['queued', { queued: 1 }],
  ['held', { held: 1 }],
  ['working', { working: 1 }],
  ['idle', {}],
])(
  '132 LT132.25: %s moves no wave: after a lit line, it goes dark',
  async (_, counts) => {
    const { send } = await open()
    await send(row({ reading: 1 }))
    await run(100)
    expect(lit(), 'the control').toHaveLength(1)
    await send(row(counts))
    await run(100)
    expect(lit()).toEqual([])
    expect([...drawn('head', 'in'), ...drawn('head', 'out')]).toEqual([])
  },
)

test('132 LT132.24: 2.2 px wide, 3.2 with more than one request; in --accent, out --success, never filled; the heads filled with the same', async () => {
  const { send } = await open()
  await send(row({ reading: 1, answering: 3 }))
  await run(100)
  const css = rulesOf(
    readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
  )
  /** An attribute, else what the sheet's rules give the element. */
  const paint = (el: Element, prop: string) => {
    let value = el.getAttribute(prop) ?? undefined
    for (const r of css) {
      if (r.inAt) continue
      let matches: boolean
      try {
        matches = el.matches(r.selector)
      } catch {
        continue
      }
      if (matches) value = declOf(r.body, prop) ?? value
    }
    return value
  }
  const [a, b] = [drawn('wave', 'in')[0]!, drawn('wave', 'out')[0]!]
  expect(a, 'the in wave').toBeDefined()
  expect(b, 'the out wave').toBeDefined()
  expect(parseFloat(paint(a, 'stroke-width')!)).toBe(2.2)
  expect(parseFloat(paint(b, 'stroke-width')!)).toBe(3.2)
  expect(paint(a, 'stroke')).toBe('var(--accent)')
  expect(paint(b, 'stroke')).toBe('var(--success)')
  expect(paint(a, 'fill')).toBe('none')
  expect(paint(b, 'fill')).toBe('none')
  expect(paint(drawn('head', 'in')[0]!, 'fill')).toBe('var(--accent)')
  expect(paint(drawn('head', 'out')[0]!, 'fill')).toBe('var(--success)')
})

// ── LT132.25: pulses ────────────────────────────────────────────────────

test.each<[Direction, string, number]>([
  ['in', 'sent', 1],
  ['out', 'answered', -1],
])(
  '132 LT132.25: %s: %s grown with nothing under way is one 80 px pulse that crosses the line in 1.1 s',
  async (dir, total, sign) => {
    const { send } = await open()
    await send(row())
    await send(row({ [total]: 1 }))
    await run(300)
    expect(waves(dir)).toHaveLength(1)
    expect(lit()).toHaveLength(1)
    const first = waves(dir)[0]!
    expect(lengthOf(first)).toBeLessThan(110)
    await run(400)
    expect((along(waves(dir)[0]!) - along(first)) * sign).toBeGreaterThan(50)
    await run(250)
    expect(lit(), 'still crossing at 0.95 s').toHaveLength(1)
    await run(300)
    expect(lit(), 'gone after 1.1 s').toEqual([])
  },
)

test('132 LT132.25: both grown in one frame: out starts 0.8 s after in', async () => {
  const { send } = await open()
  await send(row())
  await send(row({ sent: 1, answered: 1 }))
  await run(400)
  expect([waves('in').length, waves('out').length]).toEqual([1, 0])
  await run(550)
  expect([waves('in').length, waves('out').length]).toEqual([1, 1])
  await run(550)
  expect([waves('in').length, waves('out').length]).toEqual([0, 1])
  await run(600)
  expect(lit()).toEqual([])
})

test('132 LT132.15, LT132.25: the first frame of a stream makes no pulse, whatever its totals', async () => {
  const { send } = await open()
  await send(row({ sent: 5, answered: 5 }))
  await run(300)
  expect(lit()).toEqual([])
  await send(row({ sent: 6, answered: 5 }))
  await run(300)
  expect(waves('in'), 'the control').toHaveLength(1)
})

test('132 LT132.25: sent grown while the row is reading is no pulse: the steady wave, and nothing after it', async () => {
  const { send } = await open()
  await send(row())
  await send(row({ sent: 1, reading: 1 }))
  await run(200)
  expect(waves('in')).toHaveLength(1)
  expect(lengthOf(waves('in')[0]!), 'the whole line').toBeGreaterThan(400)
  await send(row({ sent: 1, working: 1 }))
  await run(100)
  expect(lit()).toEqual([])
})

test('132 LT132.25: at most one pulse of a direction on a line: a burst is not flicker', async () => {
  const { send } = await open()
  await send(row())
  let seen = 0
  for (let n = 1; n <= 8; n++) {
    await send(row({ sent: n }))
    await run(250)
    const d = waves('in')
    expect(d.length).toBeLessThanOrEqual(1)
    for (const one of d) {
      seen++
      expect(one.match(/M/g), 'one stretch').toHaveLength(1)
      expect(lengthOf(one)).toBeLessThan(110)
    }
  }
  expect(seen, 'the control').toBeGreaterThan(2)
})

// ── LT132.26: working ───────────────────────────────────────────────────

test('132 LT132.26: the sheet: a working row breathes a 3 px --accent ring 5 px outside, only under data-motion="on", 1.6 s ease-in-out without end, outside any media block', () => {
  const source = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
    .replace(/\/\*[\s\S]*?\*\//g, '')
    .replaceAll('"', "'")
  const ring = rulesOf(source).filter(
    (r) =>
      r.selector.replace(/\s+/g, ' ') ===
      ".gateway-board[data-motion='on'] .gateway-leaf[data-state='working']::after",
  )
  expect(ring).toHaveLength(1)
  expect(ring[0]!.inAt, 'outside @media').toBe(false)
  const d = (prop: string) => declOf(ring[0]!.body, prop)
  expect(d('content')).toBe("''")
  expect(d('position')).toBe('absolute')
  expect(d('inset')).toBe('-5px')
  expect(d('border') ?? d('outline')).toBe('3px solid var(--accent)')
  expect(d('animation')?.split(/\s+/).sort()).toEqual(
    ['gateway-breathe', '1.6s', 'ease-in-out', 'infinite'].sort(),
  )
  const frames =
    /@keyframes\s+gateway-breathe\s*\{((?:[^{}]*\{[^{}]*\})+)/.exec(source)?.[1]
  expect(frames, '@keyframes gateway-breathe').toBeDefined()
  expect(
    [...frames!.matchAll(/opacity:\s*([\d.]+)/g)]
      .map((m) => Number(m[1]))
      .sort(),
  ).toEqual([0.1, 0.75])
})

// ── LT132.27: the Animation switch ──────────────────────────────────────

test('132 LT132.27: after Live updates, label.check "Animation" with a role switch checkbox and its word, checked at arrival with no matchMedia', async () => {
  await open()
  const sw = toggle()
  expect(sw.type).toBe('checkbox')
  expect(sw.getAttribute('role')).toBe('switch')
  expect(sw.checked).toBe(true)
  const label = sw.closest('label')!
  expect(label.matches('label.check')).toBe(true)
  expect(label.parentElement!.matches('.gateway-routes-live')).toBe(true)
  expect(
    label.previousElementSibling!.querySelector('#gateway-routes-live'),
  ).not.toBeNull()
  expect(label.textContent).toBe(
    `${en('gateway-traffic-animation')}${en('node-usage-live-on')}`,
  )
  expect(sw.nextElementSibling!.getAttribute('aria-hidden')).toBe('true')
  expect(
    screen.getByRole('switch', { name: en('gateway-traffic-animation') }),
  ).toBe(sw)
  expect(board().getAttribute('data-motion')).toBe('on')
})

test('132 LT132.27: under reduced motion Off at arrival; the user may turn it on, and then it moves', async () => {
  system(true)
  const { send } = await open()
  expect(toggle().checked).toBe(false)
  expect(toggle().closest('label')!.textContent).toContain(
    en('node-usage-live-off'),
  )
  expect(board().getAttribute('data-motion')).toBe('off')
  await click(toggle())
  expect(toggle().checked).toBe(true)
  expect(board().getAttribute('data-motion')).toBe('on')
  await send(row({ reading: 1 }))
  await run(100)
  const before = waves('in')[0]
  await run(100)
  expect(waves('in')[0]).not.toBe(before)
})

test('132 LT132.27: it follows the system’s choice when that changes; the user’s click holds until it does', async () => {
  const turn = system(false)
  await open()
  expect(toggle().checked).toBe(true)
  turn(true)
  expect(toggle().checked).toBe(false)
  expect(board().getAttribute('data-motion')).toBe('off')
  turn(false)
  expect(toggle().checked).toBe(true)
  await click(toggle())
  await run(6000)
  expect(toggle().checked, 'the click holds').toBe(false)
  turn(true)
  turn(false)
  expect(toggle().checked, 'the system changed again').toBe(true)
})

test('132 LT132.27: it is not stored: leaving and coming back starts it again', async () => {
  await open()
  await click(toggle())
  expect(toggle().checked).toBe(false)
  navigate('#/')
  for (let i = 0; i < 3; i++) await settle()
  navigate('#/settings/gateway')
  for (let i = 0; i < 6; i++) await settle()
  expect(toggle().checked).toBe(true)
  expect(JSON.stringify({ ...localStorage })).not.toMatch(/anim|motion/i)
})

// ── LT132.28: off ───────────────────────────────────────────────────────

test.each(['the switch', 'reduced motion'])(
  '132 LT132.28, LT132.29: off by %s: the waves stand at time 0 with their heads, and no frame is asked for',
  async (how) => {
    if (how === 'reduced motion') system(true)
    const { send } = await open()
    if (how === 'the switch') await click(toggle())
    const before = asked
    await send(row({ reading: 1, answering: 1 }))
    await run(300)
    const base = all('path.gateway-line')
      .map((p) => p.getAttribute('d')!)
      .find((d) => d.endsWith(`L${CHAT_ROW.x} ${CHAT_ROW.mid}`))!
    for (const dir of ['in', 'out'] as const) {
      expect(waves(dir)).toEqual([wave(linePoints(base), dir, 0)])
      expect(drawn('head', dir)).toHaveLength(1)
    }
    const still = lit()
    await run(1000)
    expect(lit()).toEqual(still)
    expect(asked - before).toBe(0)
  },
)

test('132 LT132.28: off, a pulse is the whole line, shown still for 1.1 s', async () => {
  system(true)
  const { send } = await open()
  await send(row())
  await send(row({ sent: 1 }))
  await run(100)
  expect(waves('in')).toHaveLength(1)
  const d = waves('in')[0]!
  expect(lengthOf(d)).toBeGreaterThan(400)
  expect(drawn('head', 'in')).toHaveLength(1)
  await run(850)
  expect(waves('in')).toEqual([d])
  await run(300)
  expect(lit()).toEqual([])
  expect(drawn('head', 'in')).toEqual([])
  expect(asked).toBe(0)
})

test('132 LT132.28: off, the words and the still lines are the same as on', async () => {
  const { send } = await open()
  await send(row({ reading: 1, working: 1, held: 1 }))
  await run(100)
  const said = () => ({
    words: board().textContent,
    states: all('[data-state]', board()).map((e) =>
      e.getAttribute('data-state'),
    ),
  })
  const on = said()
  expect(on.states.length).toBeGreaterThan(0)
  await click(toggle())
  await run(100)
  expect(board().getAttribute('data-motion')).toBe('off')
  expect(said()).toEqual(on)
})

// ── LT132.29: its cost ──────────────────────────────────────────────────

/** Frames are asked for no more, and none waits. */
async function expectStill(why: string) {
  const before = asked
  await run(500)
  expect(asked - before, why).toBe(0)
  expect(pending.size, why).toBe(0)
}

/** A page with a wave under way: one frame waits, and each asks the next. */
async function moving() {
  const page = await open()
  await page.send(row({ reading: 1 }))
  await run(100)
  const before = asked
  await run(200)
  expect(asked - before, 'the loop runs').toBeGreaterThanOrEqual(3)
  expect(pending.size, 'one frame at a time').toBe(1)
  return page
}

test('132 LT132.29: nothing served, no frame is asked for', async () => {
  const { send } = await open()
  await expectStill('before any frame of the stream')
  await send(row({ queued: 1, held: 1, working: 1 }))
  await expectStill('nothing to move')
  expect(asked).toBe(0)
})

test('132 LT132.29: the loop ends by itself with the last wave', async () => {
  const { send } = await moving()
  await send(row())
  await run(100)
  await expectStill('the last wave is gone')
})

test('132 LT132.29: the loop ends by itself with the last pulse', async () => {
  const { send } = await open()
  await send(row())
  await send(row({ sent: 1 }))
  await run(200)
  expect(asked, 'the loop ran').toBeGreaterThan(0)
  await run(1100)
  await expectStill('the pulse crossed')
})

test('132 LT132.29: a hidden page asks for no frame', async () => {
  await moving()
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => 'hidden',
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
  await settle()
  expect(pending.size, 'the waiting frame is cancelled').toBe(0)
  await expectStill('hidden')
})

test('132 LT132.29: Live updates Off ends it at once', async () => {
  await moving()
  await click(section().querySelector<HTMLElement>('#gateway-routes-live')!)
  expect(pending.size).toBe(0)
  await expectStill('Live updates Off')
  expect(lit()).toEqual([])
})

test('132 LT132.29: a stream closed for more than 3 s: still lines, no frame', async () => {
  const { stream } = await moving()
  // Every later try gets a stream that sends nothing.
  stream().end()
  await settle()
  await run(3100)
  expect(lit()).toEqual([])
  await expectStill('the stream is lost')
})

test('132 LT132.29: leaving the page cancels the waiting frame', async () => {
  await moving()
  navigate('#/')
  for (let i = 0; i < 4; i++) await settle()
  expect(pending.size, 'cancelled at unmount').toBe(0)
  await expectStill('left')
})

test('132 LT132.29: a line is redrawn only when it moves; no length of an svg path is ever asked for', async () => {
  const sampled = vi.fn(() => 0)
  Object.assign(SVGElement.prototype, {
    getTotalLength: sampled,
    getPointAtLength: sampled,
  })
  await moving()
  const svg = section().querySelector('svg.gateway-lines')!
  const changed = new Set<Node>()
  const watch = new MutationObserver((r) =>
    r.forEach((m) => changed.add(m.target)),
  )
  watch.observe(svg, { subtree: true, childList: true, attributes: true })
  await run(300)
  watch.disconnect()
  expect([...changed], 'the in wave alone, and its heads not at all').toEqual(
    drawn('wave', 'in'),
  )
  expect(
    all('path.gateway-line').filter((p) =>
      p.getAttribute('d')!.endsWith(` ${OTHER_ROW.mid}`),
    ),
    'the other path’s row has a line, which stays still',
  ).toHaveLength(1)
  expect(sampled).not.toHaveBeenCalled()
})

// ── The layout changing under a wave ────────────────────────────────────

/** A ResizeObserver the test fires: the change of size of the tree. */
function resizing() {
  const observers: { cb: () => void; targets: Element[] }[] = []
  vi.stubGlobal(
    'ResizeObserver',
    class {
      entry: { cb: () => void; targets: Element[] }
      constructor(cb: () => void) {
        this.entry = { cb, targets: [] }
        observers.push(this.entry)
      }
      observe(t: Element) {
        this.entry.targets.push(t)
      }
      unobserve() {}
      disconnect() {
        this.entry.targets = []
      }
    },
  )
  return () => {
    const tree = section().querySelector('.gateway-tree')!
    const mine = observers.filter((o) => o.targets.includes(tree))
    expect(mine, 'the tree is observed').toHaveLength(1)
    act(() => mine[0]!.cb())
  }
}

test('132 LT132.9, LT132.24: a row that moves takes its wave with it at the resize redraw', async () => {
  const resize = resizing()
  const { send } = await open()
  await send(row({ reading: 1 }))
  await run(100)
  expect(Math.abs(end(waves('in')[0]!).y - CHAT_ROW.mid)).toBeLessThan(10)
  moved = 40
  resize()
  await run(100)
  expect(waves('in')).toHaveLength(1)
  expect(Math.abs(end(waves('in')[0]!).y - (CHAT_ROW.mid + 40))).toBeLessThan(
    10,
  )
  const heads = drawn('head', 'in')
    .flatMap((h) => triangles(h.getAttribute('d')!))
    .filter((t) => t.x > 320)
  expect(heads.length).toBeGreaterThan(0)
  for (const t of heads)
    expect(Math.abs(t.y - (CHAT_ROW.mid + 40))).toBeLessThan(12)
})

test('132 LT132.25: a lit row dropped from the routes takes its wave and heads with it', async () => {
  const other = {
    name: 'other',
    available: true,
    instances: [inst({ id: 'bb' })],
  }
  const chat = BODY.paths[0]!
  let body = {
    paths: [{ ...chat, models: [...chat.models, other] }],
  }
  const { send } = await open(() => body)
  await send(row({ reading: 1 }), row({ model: 'other', id: 'bb', reading: 1 }))
  await run(100)
  expect(waves('in'), 'the control: both rows lit').toHaveLength(2)
  expect(drawn('head', 'in')).toHaveLength(2)
  /** The y of the row of each wave that ends on a row, top first. */
  const rowEnds = () =>
    waves('in')
      .map(end)
      .filter((p) => Math.abs(p.x - CHAT_ROW.x) < 3)
      .map((p) => Math.round(p.y / 10) * 10)
      .sort()
  expect(rowEnds()).toHaveLength(2)
  body = BODY
  await run(5200)
  expect(all('li.gateway-leaf')).toHaveLength(2)
  expect(rowEnds(), 'the row that stays, alone').toHaveLength(1)
  expect(Math.abs(rowEnds()[0]! - CHAT_ROW.mid)).toBeLessThan(10)
  // The frame held still counts the instance gone: on the path's node, and
  // nothing else is left of the old row's lane.
  const toNode = waves('in')
    .map(end)
    .filter((p) => Math.abs(p.x - CHAT_NODE.x) < 3)
  expect(toNode).toHaveLength(1)
  expect(section().querySelectorAll('path.gateway-wave')).toHaveLength(2)
  expect(section().querySelectorAll('path.gateway-head')).toHaveLength(2)
  await send(row({ reading: 1 }))
  await run(100)
  expect(section().querySelectorAll('path.gateway-wave')).toHaveLength(1)
  expect(section().querySelectorAll('path.gateway-head')).toHaveLength(1)
})

// ── LT132.29: the loop starts again, and stays ended ────────────────────

/** The loop runs: one frame waits and each asks the next, over a lit line. */
async function expectMoving(why: string) {
  await run(100)
  const before = asked
  await run(200)
  expect(asked - before, why).toBeGreaterThanOrEqual(3)
  expect(pending.size, why).toBe(1)
  expect(waves('in'), why).toHaveLength(1)
}

function show(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

test('132 LT132.29: hidden then visible: the loop starts again with the new stream’s frame', async () => {
  const { send } = await moving()
  show('hidden')
  await settle()
  await expectStill('hidden')
  show('visible')
  await settle()
  await send(row({ reading: 1 }))
  await expectMoving('visible again')
})

test('132 LT132.29: Live updates Off then On: the loop starts again with the new stream’s frame', async () => {
  const { send } = await moving()
  const live = () =>
    section().querySelector<HTMLElement>('#gateway-routes-live')!
  await click(live())
  await expectStill('Off')
  await click(live())
  await send(row({ reading: 1 }))
  await expectMoving('On again')
})

test('132 LT132.27, LT132.29: Animation Off then On mid-wave: the loop starts again with no new frame', async () => {
  await moving()
  await click(toggle())
  await expectStill('Off')
  await click(toggle())
  await expectMoving('On again')
})

test('132 LT132.29: stopped at unmount, the waves stay stopped: a late redraw’s run() asks for no frame', () => {
  manualFrames()
  const svg = document.createElementNS('http://www.w3.org/2000/svg', 'svg')
  const motion = new Motion(svg)
  const line = JSON.stringify(['chat', 'row'])
  motion.layout([{ key: line, d: STRAIGHT }])
  const counts = {
    queued: 0,
    receiving: 0,
    held: 0,
    reading: 1,
    working: 0,
    answering: 0,
    answered: 0,
  }
  motion.update(
    {
      rows: { [line]: counts },
      nodes: {},
      gateway: counts,
      speeds: {},
      frame: { traffic: [], engines: [] },
      pulses: [],
    },
    true,
  )
  expect(pending.size, 'the control: the loop runs').toBe(1)
  motion.stop()
  expect(pending.size).toBe(0)
  motion.run()
  expect(pending.size, 'no frame after stop').toBe(0)
})

// ── The design review ───────────────────────────────────────────────────

/** The rules of the sheet: all at top level, or those of the forced-colours
 * blocks. */
function sheet(forced: boolean) {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  if (!forced) return rulesOf(css).filter((r) => !r.inAt)
  return [...css.matchAll(/@media \(forced-colors: active\)\s*\{/g)].flatMap(
    (m) => {
      let depth = 1
      let i = m.index + m[0].length
      for (; i < css.length && depth > 0; i++)
        if (css[i] === '{') depth++
        else if (css[i] === '}') depth--
      return rulesOf(css.slice(m.index + m[0].length, i - 1))
    },
  )
}

/** The page's nesting of `html`, and its element of class `name`. */
function placed(html: string, name: string) {
  const host = document.createElement('div')
  host.innerHTML = html
  return host.querySelector(`.${name}`)!
}

/** Whether the element is one of the rule's; a part of a list cut inside
 * `:has()` is no selector, and none of these rules. */
function reaches(el: Element, selector: string) {
  return selector.split(',').some((s) => {
    try {
      return !s.includes('::') && el.matches(s.trim())
    } catch {
      return false
    }
  })
}

const declared = (el: Element, prop: string, forced: boolean) =>
  sheet(forced)
    .filter((r) => reaches(el, r.selector))
    .map((r) => declOf(r.body, prop))
    .filter((v) => v !== undefined)

test('132 LT132.27 (design review): the Animation label wraps, so it holds at 320 px with larger or spaced text', () => {
  const label = placed(
    '<div class="gateway-routes-live"><label class="check"></label></div>',
    'check',
  )
  expect(declared(label, 'flex-wrap', false).at(-1)).toBe('wrap')
})

test('132 LT132.10 (design review): in forced colours the arrowheads are edged in Canvas, apart from the line under them', () => {
  const head = placed(
    '<div class="gateway-tree"><svg class="gateway-lines"><path class="gateway-head" data-direction="in"></path></svg></div>',
    'gateway-head',
  )
  expect(declared(head, 'stroke', true).at(-1)?.toLowerCase()).toBe('canvas')
})

// ── Strings (section 6) ─────────────────────────────────────────────────

test('132 strings: gateway-traffic-animation is "Animation"', () => {
  const file = JSON.parse(
    readFileSync(join(import.meta.dirname, 'strings/en_US.json'), 'utf8'),
  ) as Record<string, string>
  expect(file['gateway-traffic-animation']).toBe('Animation')
})
