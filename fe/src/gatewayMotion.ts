// The waves of the gateway's tree (fe/briefs/132-gateway-live-traffic.md,
// slice LT4c): which lines move, their pulses and the one animation loop. The
// geometry is gatewayLines.ts's. A frame of the loop reads no layout: each
// line's points are kept until its `d` changes.
import {
  arrowheads,
  linePoints,
  wave,
  type Direction,
  type Point,
} from './gatewayLines.ts'
import type { Counts, Live } from './gatewayTraffic.ts'

/** How long a pulse takes to cross its line, and its length in px. */
const PULSE_MS = 1100
const PULSE_PX = 80
/** When both pulses come in one frame, out starts this much after in. */
const AFTER_MS = 800

const DIRECTIONS = ['in', 'out'] as const

const requests = (c: Counts | undefined, direction: Direction) =>
  c === undefined
    ? 0
    : direction === 'in'
      ? c.receiving + c.reading
      : c.answering

type Lane = {
  wave: SVGPathElement
  head: SVGPathElement
  /** The heads' `d`, worked out once. */
  heads: string
}

type Line = {
  d: string
  points: Point[] | null
  lanes: Partial<Record<Direction, Lane>>
}

export class Motion {
  private lines = new Map<string, Line>()
  private counts = new Map<string, Counts>()
  /** By line and direction: when the pulse starts. */
  private pulses = new Map<string, number>()
  private seen: Live['frame'] | null = null
  private moving = false
  private frame: number | null = null
  private timer: ReturnType<typeof setTimeout> | undefined
  private stopped = false

  private svg: SVGSVGElement

  constructor(svg: SVGSVGElement) {
    this.svg = svg
  }

  /** The lines as last laid out. */
  layout(lines: { key: string; d: string }[]) {
    const before = this.lines
    this.lines = new Map()
    for (const { key, d } of lines) {
      const line = before.get(key) ?? { d, points: null, lanes: {} }
      before.delete(key)
      if (line.d !== d) {
        line.d = d
        line.points = null
        for (const direction of DIRECTIONS) this.drop(line, direction)
      }
      this.lines.set(key, line)
    }
    for (const line of before.values())
      for (const direction of DIRECTIONS) this.drop(line, direction)
    // A pulse on a line that is gone ends with it.
    for (const pulse of this.pulses.keys())
      if (!this.lines.has(pulse.slice(pulse.indexOf(' ') + 1)))
        this.pulses.delete(pulse)
  }

  /** What the frame held says, and whether it moves. */
  update(live: Live | null, moving: boolean) {
    this.moving = moving
    this.counts = new Map(
      live === null
        ? []
        : [
            ...Object.entries(live.rows),
            ...Object.entries(live.nodes).map(
              ([key, node]) => [key, node.own] as const,
            ),
          ],
    )
    if (live === null) this.pulses.clear()
    else if (live.frame !== this.seen) {
      const now = performance.now()
      for (const { line, direction } of live.pulses) {
        const key = `${direction} ${line}`
        // One at a time: a burst is not flicker.
        const start = this.pulses.get(key)
        if (start !== undefined && now < start + PULSE_MS) continue
        const both =
          direction === 'out' &&
          live.pulses.some((p) => p.line === line && p.direction === 'in')
        this.pulses.set(key, both ? now + AFTER_MS : now)
      }
    }
    this.seen = live?.frame ?? null
    this.run()
  }

  /** Paints now, and asks for the next frame only while something moves. */
  run() {
    // A resize frame may still come between the page's two cleanups.
    if (this.stopped) return
    clearTimeout(this.timer)
    const now = performance.now()
    let steady = false
    for (const [key, line] of this.lines)
      for (const direction of DIRECTIONS)
        if (this.paint(key, line, direction, now)) steady = true
    for (const [key, start] of this.pulses)
      if (now >= start + PULSE_MS) this.pulses.delete(key)
    if (this.moving && (steady || this.pulses.size > 0)) {
      this.frame ??= requestAnimationFrame(() => {
        this.frame = null
        this.run()
      })
      return
    }
    this.cancel()
    // Still, a pulse only appears and goes.
    if (this.pulses.size > 0) {
      const next = Math.min(
        ...[...this.pulses.values()].map((start) =>
          start > now ? start : start + PULSE_MS,
        ),
      )
      this.timer = setTimeout(() => this.run(), next - now)
    }
  }

  stop() {
    this.stopped = true
    this.cancel()
    clearTimeout(this.timer)
  }

  private cancel() {
    if (this.frame !== null) cancelAnimationFrame(this.frame)
    this.frame = null
  }

  /** One lane of one line at `now`; true for a steady wave. */
  private paint(
    key: string,
    line: Line,
    direction: Direction,
    now: number,
  ): boolean {
    const count = requests(this.counts.get(key), direction)
    const pulse = `${direction} ${key}`
    if (count > 0) this.pulses.delete(pulse)
    const start = this.pulses.get(pulse)
    const crossing =
      start !== undefined && now >= start && now < start + PULSE_MS
    if (count === 0 && !crossing) {
      this.drop(line, direction)
      return false
    }
    const points = (line.points ??= linePoints(line.d))
    const time = this.moving ? now : 0
    let stretch
    if (count === 0 && this.moving) {
      const length = points.at(-1)?.s ?? 0
      const to = ((length + PULSE_PX) * (now - start!)) / PULSE_MS
      const front = direction === 'in' ? to : length + PULSE_PX - to
      stretch = { from: front - PULSE_PX, to: front }
    }
    const lane = (line.lanes[direction] ??= this.make(points, direction))
    set(lane.wave, 'd', wave(points, direction, time, stretch))
    set(lane.wave, 'stroke-width', count > 1 ? '3.2' : '2.2')
    set(lane.head, 'd', stretch ? '' : lane.heads)
    return count > 0
  }

  /** The waves stand under every head. */
  private make(points: Point[], direction: Direction): Lane {
    const path = (kind: string) => {
      const el = document.createElementNS('http://www.w3.org/2000/svg', 'path')
      el.setAttribute('class', `gateway-${kind}`)
      el.setAttribute('data-direction', direction)
      return el
    }
    const lane = {
      wave: path('wave'),
      head: path('head'),
      heads: arrowheads(points, direction),
    }
    this.svg.insertBefore(
      lane.wave,
      this.svg.querySelector(':scope > .gateway-head'),
    )
    this.svg.appendChild(lane.head)
    return lane
  }

  private drop(line: Line, direction: Direction) {
    line.lanes[direction]?.wave.remove()
    line.lanes[direction]?.head.remove()
    delete line.lanes[direction]
  }
}

function set(el: Element, name: string, value: string) {
  if (el.getAttribute(name) !== value) el.setAttribute(name, value)
}
