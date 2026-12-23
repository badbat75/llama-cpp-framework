// Brief 132 (fe/briefs/132-gateway-live-traffic.md), slice LT4a, LT132.9: the
// lines' geometry, given boxes. The corner may be drawn with any command: only
// the points the commands end at are read.
import { expect, test } from 'vitest'
import { nodeLine, rowLine, type Box } from './gatewayLines.ts'

type Point = [number, number]

/** The point each command of a `d` ends at, the pen followed. */
function points(d: string): Point[] {
  const out: Point[] = []
  let x = 0
  let y = 0
  for (const m of d.matchAll(/([MLHVQCAmlhvqca])([^A-Za-z]*)/g)) {
    const cmd = m[1]!
    const n = (m[2]!.match(/-?(\d+\.?\d*|\.\d+)(e-?\d+)?/g) ?? []).map(Number)
    const up = cmd.toUpperCase()
    const rel = cmd !== up
    const size = { M: 2, L: 2, H: 1, V: 1, Q: 4, C: 6, A: 7 }[up]!
    for (let i = 0; i + size <= n.length; i += size) {
      const a = n.slice(i, i + size)
      if (up === 'H') x = rel ? x + a[0]! : a[0]!
      else if (up === 'V') y = rel ? y + a[0]! : a[0]!
      else {
        x = rel ? x + a[size - 2]! : a[size - 2]!
        y = rel ? y + a[size - 1]! : a[size - 1]!
      }
      out.push([x, y])
    }
  }
  return out
}

const CLIENTS: Box = { x: 24, y: 24, width: 100, height: 44 }
const NODE: Box = { x: 76, y: 200, width: 160, height: 40 }
const ROW: Box = { x: 128, y: 260, width: 600, height: 64 }
const NEXT: Box = { ...ROW, y: 332 }
// The trunks stand midway between the two left edges.
const T1 = 50
const T2 = 102

test('132 LT132.9: a node line starts under Clients on the trunk, turns a 12 px corner and ends at the node, at half its height', () => {
  const d = nodeLine(CLIENTS, NODE)
  expect(d, 'a d that begins with a move').toMatch(/^M/)
  const p = points(d)
  expect(p[0]).toEqual([T1, 68])
  expect(p, 'the corner begins 12 px above the node line').toContainEqual([
    T1,
    208,
  ])
  expect(p, 'and ends 12 px further right').toContainEqual([T1 + 12, 220])
  expect(p.at(-1)).toEqual([76, 220])
})

test('132 LT132.9: a row line begins at Clients and goes on through its node, from the node bottom down a second trunk, the same corner, to the row left edge at half its height', () => {
  const p = points(rowLine(CLIENTS, NODE, ROW))
  expect(p[0]).toEqual([T1, 68])
  expect(p, 'the first corner').toContainEqual([T1, 208])
  expect(p, 'the second trunk, from the node bottom').toContainEqual([T2, 240])
  expect(p, 'the second corner begins').toContainEqual([T2, 280])
  expect(p, 'and ends').toContainEqual([T2 + 12, 292])
  expect(p.at(-1)).toEqual([128, 292])
})

test('132 LT132.9: two rows under one node share both trunks and end each at its own row', () => {
  const a = points(rowLine(CLIENTS, NODE, ROW))
  const b = points(rowLine(CLIENTS, NODE, NEXT))
  expect(a[0]).toEqual(b[0])
  expect(b).toContainEqual([T2, 240])
  expect(a.at(-1)).toEqual([128, 292])
  expect(b.at(-1)).toEqual([128, 364])
})

test('132 LT132.9: the trunk follows the boxes given: a narrower indent moves it', () => {
  const p = points(nodeLine({ ...CLIENTS, x: 10 }, { ...NODE, x: 36 }))
  expect(p[0]).toEqual([23, 68])
  expect(p.at(-1)).toEqual([36, 220])
})
