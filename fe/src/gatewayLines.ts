// The geometry of the lines of the gateway's tree (brief 132 LT132.9): boxes
// in the svg's own coordinates to the `d` of a path, no React and no DOM. Each
// trunk stands midway between the left edge of the box above and that of the
// box it enters, so no breakpoint is known here.

/** A box as the page lays it out, in the svg's own coordinates. */
export type Box = { x: number; y: number; width: number; height: number }

/** The radius of a corner. */
const R = 12

const midX = (a: Box, b: Box) => (a.x + b.x) / 2
const midY = (b: Box) => b.y + b.height / 2

/** From under Clients down the trunk and round the corner, to the right of
 * the trunk at the node's half height. */
function toNode(clients: Box, node: Box): string {
  const x = midX(clients, node)
  const y = midY(node)
  return `M${x} ${clients.y + clients.height}V${y - R}Q${x} ${y} ${x + R} ${y}`
}

/** The `d` of a path node's line: from Clients to the node. */
export function nodeLine(clients: Box, node: Box): string {
  return `${toNode(clients, node)}L${node.x} ${midY(node)}`
}

/** The `d` of a row's line: from Clients, past its path's node, to the row.
 * The turn into the second trunk lies under the node, which covers it. */
export function rowLine(clients: Box, node: Box, row: Box): string {
  const x = midX(node, row)
  const from = midY(node)
  const to = midY(row)
  return `${toNode(clients, node)}H${x - R}Q${x} ${from} ${x} ${from + R}V${node.y + node.height}V${to - R}Q${x} ${to} ${x + R} ${to}L${row.x} ${to}`
}

/** A point of a line, `s` px along it, with the unit normal of the line
 * there, to the right of the way from Clients. */
export type Point = {
  x: number
  y: number
  s: number
  nx: number
  ny: number
}

export type Direction = 'in' | 'out'

/** The most between two points, the wave's lane, height, length and speed in
 * px (brief 132 LT132.24). */
const STEP = 3
const LANE = 5.5
const AMPLITUDE = 3.6
const LENGTH = 24
const SPEED = 70
/** Over how much of each end of a line the wave flattens. */
const FLAT = 10
/** How far apart the arrowheads stand. */
const HEADS = 96
/** In's lane is on one side and travels forward; out's is the other way. */
const sideOf = (direction: Direction) => (direction === 'in' ? -1 : 1)

/** The points of a line from its own segments (brief 132 LT132.29): a `d` of
 * M, L, H, V and Q. */
export function linePoints(d: string): Point[] {
  const points: Point[] = []
  let x = 0
  let y = 0
  let s = 0
  for (const [, command, args] of d.matchAll(/([MLHVQ])([^MLHVQ]*)/g)) {
    const n = args!.trim().split(/[ ,]+/).map(Number)
    if (command === 'M') {
      x = n[0]!
      y = n[1]!
      continue
    }
    const [x1, y1] =
      command === 'H'
        ? [n[0]!, y]
        : command === 'V'
          ? [x, n[0]!]
          : [n[n.length - 2]!, n[n.length - 1]!]
    // A straight stretch is a curve with its control halfway.
    const [cx, cy] =
      command === 'Q' ? [n[0]!, n[1]!] : [(x + x1) / 2, (y + y1) / 2]
    const count = Math.ceil(
      (Math.hypot(cx - x, cy - y) + Math.hypot(x1 - cx, y1 - cy)) / STEP,
    )
    let px = x
    let py = y
    for (let k = points.length === 0 ? 0 : 1; k <= count; k++) {
      const t = k / count
      const u = 1 - t
      const qx = u * u * x + 2 * u * t * cx + t * t * x1
      const qy = u * u * y + 2 * u * t * cy + t * t * y1
      const tx = u * (cx - x) + t * (x1 - cx)
      const ty = u * (cy - y) + t * (y1 - cy)
      const m = Math.hypot(tx, ty) || 1
      s += Math.hypot(qx - px, qy - py)
      px = qx
      py = qy
      points.push({ x: qx, y: qy, s, nx: -ty / m, ny: tx / m })
    }
    x = x1
    y = y1
  }
  return points
}

const xy = (x: number, y: number) => `${x.toFixed(1)} ${y.toFixed(1)}`

/** The `d` of the wave of a line at a time in ms, whole or along a stretch in
 * px from the line's start (LT132.24). A stretch is a pulse: it swells in its
 * middle and ends flat. */
export function wave(
  points: Point[],
  direction: Direction,
  time: number,
  stretch?: { from: number; to: number },
): string {
  const side = sideOf(direction)
  const length = points.at(-1)?.s ?? 0
  const moved = (side * time * SPEED) / 1000
  let d = ''
  for (const { x, y, s, nx, ny } of points) {
    let height = AMPLITUDE * Math.min(1, s / FLAT, (length - s) / FLAT)
    if (stretch) {
      const { from, to } = stretch
      if (s < from || s > to) continue
      height *= 1.5 * Math.sin((Math.PI * (s - from)) / (to - from))
    }
    const w =
      side * LANE + height * Math.sin(((s + moved) * 2 * Math.PI) / LENGTH)
    d += (d ? 'L' : 'M') + xy(x + nx * w, y + ny * w)
  }
  return d
}

/** One filled triangle `at` px along the line, none where the line turns. */
function head(points: Point[], direction: Direction, at: number): string {
  const i = points.findIndex((p) => p.s >= at)
  const b = points[i]
  if (b === undefined) return ''
  const turns = points.some(
    (p) =>
      Math.abs(p.s - at) <= 6 &&
      Math.abs(p.nx - b.nx) + Math.abs(p.ny - b.ny) > 0.01,
  )
  if (turns) return ''
  const side = sideOf(direction)
  // The way it points: along the line for in, back for out.
  const [tx, ty] = [-side * b.ny, side * b.nx]
  const back = b.s - at
  const cx = b.x - back * b.ny + side * LANE * b.nx
  const cy = b.y + back * b.nx + side * LANE * b.ny
  const corner = (along: number, across: number) =>
    xy(cx + tx * along + b.nx * across, cy + ty * along + b.ny * across)
  return `M${corner(6, 0)}L${corner(-5, 5.5)}L${corner(-5, -5.5)}Z`
}

/** The `d` of a lane's filled arrowheads (LT132.24): one more for in where the
 * line reaches the engine. */
export function arrowheads(points: Point[], direction: Direction): string {
  const length = points.at(-1)?.s ?? 0
  let d = ''
  for (let at = direction === 'in' ? 28 : 20; at < length - 6; at += HEADS)
    d += head(points, direction, at)
  if (direction === 'in') d += head(points, direction, length - 7)
  return d
}
