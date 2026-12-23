// The live traffic of the gateway's tree (fe/briefs/132-gateway-live-traffic.md,
// slice LT4b): the stream of `GET /api/gateway/traffic`, when it is open and
// tried again, and where each count of a frame is said.
import { useEffect, useState, useSyncExternalStore } from 'react'
import {
  apiError,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import type { Direction } from './gatewayLines.ts'
import type { Block, Row } from './GatewayTree.tsx'
import { followStream } from './logStream.ts'
import type { SignedOut } from './session.ts'

const PHASES = [
  'queued',
  'receiving',
  'held',
  'reading',
  'working',
  'answering',
] as const

type Phases = Record<(typeof PHASES)[number], number>

type TrafficRow = Phases & {
  path: string
  model: string | null
  engine: string | null
  id: string | null
  sent: number
  answered: number
}

const RATES = [
  'readingRate',
  'answeringRate',
  'lastReadingRate',
  'lastAnsweringRate',
] as const

/** The engine's token counts for its one request (brief 134 LT134.21). */
const TOKENS = ['promptRead', 'promptTotal', 'written'] as const

/** Tokens per second and token counts, null when not known. */
export type Rates = Record<
  (typeof RATES)[number] | (typeof TOKENS)[number],
  number | null
>

type Speed = Rates & { engine: string; id: string; model: string }

export type Frame = { traffic: TrafficRow[]; engines: Speed[] }

const isName = (v: unknown) => v === null || typeof v === 'string'
const isCount = (v: unknown): v is number =>
  typeof v === 'number' && Number.isFinite(v) && v >= 0

const isRow = (v: unknown): v is TrafficRow =>
  isRecord(v) &&
  typeof v.path === 'string' &&
  isName(v.model) &&
  isName(v.engine) &&
  isName(v.id) &&
  [...PHASES, 'sent', 'answered'].every((k) => isCount(v[k]))

function speedIn(v: unknown): Speed[] {
  if (
    !isRecord(v) ||
    typeof v.engine !== 'string' ||
    typeof v.id !== 'string' ||
    typeof v.model !== 'string'
  )
    return []
  const rates = Object.fromEntries([
    ...RATES.map((k) => [k, isCount(v[k]) ? v[k] : null]),
    ...TOKENS.map((k) => [
      k,
      Number.isInteger(v[k]) && isCount(v[k]) ? v[k] : null,
    ]),
  ]) as Rates
  return [{ ...rates, engine: v.engine, id: v.id, model: v.model }]
}

/** A `traffic` event's data, null when it is not a frame. */
function frameIn(data: string): Frame | null {
  let body: unknown
  try {
    body = JSON.parse(data)
  } catch {
    return null
  }
  if (!isRecord(body) || !Array.isArray(body.traffic)) return null
  return {
    traffic: body.traffic.filter(isRow),
    engines: Array.isArray(body.engines) ? body.engines.flatMap(speedIn) : [],
  }
}

/** The page's row of a model and an instance. */
export const rowKey = (model: string, engine: string, id: string) =>
  JSON.stringify([model, engine, id])

/** How long a lost stream's last frame stays. */
const GRACE_MS = 3000
/** How long an answer that no phase shows is said. */
const ANSWERED_MS = 3000
const FIRST_WAIT_MS = 1000
const LAST_WAIT_MS = 30_000

/** Why no numbers are shown. */
export type Lost = 'lost' | 'full' | 'unsupported'

type Growth = { key: string; row: TrafficRow; n: number }

export type Traffic = {
  /** The last frame held, null when there is none. */
  frame: Frame | null
  /** What `answered` grew by lately, row by row. */
  answered: Growth[]
  /** The rows whose totals grew with the last frame, each way. */
  pulses: { row: TrafficRow; direction: Direction }[]
  lost: Lost | null
}

const NONE: Traffic = { frame: null, answered: [], pulses: [], lost: null }

const trafficKey = (r: TrafficRow) =>
  JSON.stringify([r.path, r.model, r.engine, r.id])

const visibility = (changed: () => void) => {
  document.addEventListener('visibilitychange', changed)
  return () => document.removeEventListener('visibilitychange', changed)
}
const isVisible = () => document.visibilityState !== 'hidden'

export type TrafficCallbacks = {
  onSignedOut: (reason: SignedOut) => void
  onNotInstalled: () => void
}

/** The stream, open while `wanted` and the page is visible. `seen` gets the
 * rows of a frame that show traffic in this stream. */
export function useTraffic(
  wanted: boolean,
  callbacks: { readonly current: TrafficCallbacks },
  seen: (rows: TrafficRow[]) => void,
): Traffic {
  const visible = useSyncExternalStore(visibility, isVisible)
  const open = wanted && visible
  const [traffic, setTraffic] = useState<Traffic>(NONE)

  useEffect(() => {
    if (!open) return
    const controller = new AbortController()
    const { signal } = controller
    let wait = FIRST_WAIT_MS
    let again: ReturnType<typeof setTimeout> | undefined
    let grace: ReturnType<typeof setTimeout> | undefined
    let refused: Lost | null = null
    let growths: (Growth & { until: ReturnType<typeof setTimeout> })[] = []

    const armGrace = () => {
      grace ??= setTimeout(() => {
        grace = undefined
        setTraffic({ ...NONE, lost: refused ?? 'lost' })
      }, GRACE_MS)
    }

    const run = async () => {
      let openedAt: number | null = null
      // The first frame of each stream is the zero of the comparisons.
      let before: Map<string, number> | null = null
      const end = await followStream('/api/gateway/traffic', {}, signal, {
        open: () => {
          openedAt = Date.now()
        },
        chunk: () => undefined,
        event: (name, data) => {
          const frame = name === 'traffic' ? frameIn(data) : null
          if (frame === null) return
          clearTimeout(grace)
          grace = undefined
          refused = null
          const active: TrafficRow[] = []
          const pulses: Traffic['pulses'] = []
          const totals = new Map<string, number>()
          const sent = new Map<string, number>()
          for (const row of frame.traffic) {
            const key = trafficKey(row)
            const grew =
              before === null ? 0 : row.answered - (before.get(key) ?? 0)
            const tried =
              before !== null && row.sent > (before.get(`sent${key}`) ?? 0)
            totals.set(key, row.answered)
            sent.set(`sent${key}`, row.sent)
            if (grew > 0 || tried || PHASES.some((k) => row[k] > 0))
              active.push(row)
            if (tried) pulses.push({ row, direction: 'in' })
            if (grew > 0) pulses.push({ row, direction: 'out' })
            if (grew > 0 && row.answering === 0) {
              const growth = {
                key,
                row,
                n: grew,
                until: setTimeout(() => {
                  growths = growths.filter((g) => g !== growth)
                  setTraffic((now) => ({ ...now, answered: growths }))
                }, ANSWERED_MS),
              }
              growths = [...growths, growth]
            }
          }
          before = new Map([...totals, ...sent])
          seen(active)
          setTraffic({ frame, answered: growths, pulses, lost: null })
        },
      })
      if (signal.aborted) return
      const reply: Reply | null = end.kind === 'refused' ? end.reply : null
      const key = reply === null ? '' : apiError(reply.body)?.key
      if (reply !== null) {
        if (sessionEnded(reply)) return callbacks.current.onSignedOut('ended')
        if (sessionRevoked(reply))
          return callbacks.current.onSignedOut('revoked')
        if (reply.status === 422 && key === 'gateway-not-installed')
          return callbacks.current.onNotInstalled()
      }
      refused =
        reply?.status === 429 && key === 'gateway-traffic-full'
          ? 'full'
          : reply?.status === 422 && key === 'gateway-traffic-unsupported'
            ? 'unsupported'
            : null
      if (refused !== null) {
        const lost = refused
        setTraffic((now) => ({ ...now, lost }))
      }
      armGrace()
      if (openedAt !== null && Date.now() - openedAt >= LAST_WAIT_MS)
        wait = FIRST_WAIT_MS
      let delay = LAST_WAIT_MS
      if (refused === null) {
        delay = wait
        wait = Math.min(wait * 2, LAST_WAIT_MS)
      }
      again = setTimeout(() => void run(), delay)
    }

    armGrace()
    void run()
    return () => {
      controller.abort()
      clearTimeout(again)
      clearTimeout(grace)
      for (const g of growths) clearTimeout(g.until)
      setTraffic(NONE)
    }
  }, [open, callbacks, seen])

  return traffic
}

/** The counts said at one place. */
export type Counts = Phases & { answered: number }

const none = (): Counts => ({
  queued: 0,
  receiving: 0,
  held: 0,
  reading: 0,
  working: 0,
  answering: 0,
  answered: 0,
})

export type Live = {
  /** By block key and row key (`at`); a block's own li has the row key ''. */
  rows: Record<string, Counts>
  /** By block key: all the frame's rows of the path, and those no row carries. */
  nodes: Record<string, { all: Counts; own: Counts }>
  gateway: Counts
  /** By row key. */
  speeds: Record<string, Rates>
  /** The frame said, and the lines its grown totals pulse. */
  frame: Frame
  pulses: { line: string; direction: Direction }[]
}

export const at = (block: Block, row: Row | null) =>
  JSON.stringify([block.key, row?.key ?? ''])

/** Where a held request with no instance is drawn: the model's only row under
 * the path, else the only one a switch brings up (brief 132, section 1). */
function heldOn(rows: Row[], model: string): Row | undefined {
  const of = rows.filter((r) => r.model === model)
  if (of.length === 1) return of[0]
  const coming = of.filter(
    ({ instance: i }) =>
      i.switching?.target === i.id || i.state === 'activating',
  )
  return coming.length === 1 ? coming[0] : undefined
}

export function liveOf(blocks: Block[], { frame, answered, pulses }: Traffic) {
  if (frame === null) return null
  const live: Live = {
    rows: {},
    nodes: {},
    gateway: none(),
    speeds: {},
    frame,
    pulses: [],
  }
  for (const block of blocks) {
    live.nodes[block.key] = { all: none(), own: none() }
    for (const row of block.rows) live.rows[at(block, row)] = none()
    if (block.self) live.rows[at(block, null)] = none()
  }
  const unknown = blocks.find((b) => b.path === null)

  /** The place of a frame's row: its key in `rows`, or none when only the
   * path's node can say it. */
  const placeOf = (r: TrafficRow, block: Block | undefined) => {
    if (block?.self) return at(block, null)
    if (r.model === null || r.engine === null || r.id === null) return
    const key = rowKey(r.model, r.engine, r.id)
    for (const b of [block, unknown]) {
      const row = b?.rows.find((one) => one.key === key)
      if (b !== undefined && row !== undefined) return at(b, row)
    }
  }

  for (const r of frame.traffic) {
    const block = blocks.find((b) => b.path === r.path)
    const node = block && live.nodes[block.key]
    const key = placeOf(r, block)
    const place = key === undefined ? undefined : live.rows[key]
    const held =
      r.engine === null && r.model !== null && block !== undefined
        ? heldOn(block.rows, r.model)
        : undefined
    for (const k of PHASES) {
      live.gateway[k] += r[k]
      if (node) node.all[k] += r[k]
      // A queued request has no model yet: it is the path's.
      const to =
        k === 'queued' && !block?.self
          ? undefined
          : k === 'held' && held !== undefined
            ? live.rows[at(block!, held)]
            : place
      const counts = to ?? node?.own
      if (counts) counts[k] += r[k]
    }
  }
  for (const g of answered) {
    const key = placeOf(
      g.row,
      blocks.find((b) => b.path === g.row.path),
    )
    if (key !== undefined) live.rows[key]!.answered += g.n
  }
  for (const { row, direction } of pulses) {
    const block = blocks.find((b) => b.path === row.path)
    const line = placeOf(row, block) ?? block?.key
    if (line !== undefined) live.pulses.push({ line, direction })
  }
  for (const s of frame.engines)
    live.speeds[rowKey(s.model, s.engine, s.id)] = s
  return live
}

/** What a branch is remembered by (brief 135 LT135.16), null for a path that
 * does not fold. */
export const branchOf = (block: Block) =>
  block.self || block.rows.length === 0 ? null : (block.path ?? 'unknown')

/** The frame as the folded tree says it: a folded path's node holds its own
 * counts and its rows', and its rows' pulses cross its line (LT135.10, .12). */
export function foldLive(live: Live, blocks: Block[], folded: string[]): Live {
  const nodes = { ...live.nodes }
  const moved = new Map<string, string>()
  for (const block of blocks) {
    const branch = branchOf(block)
    if (branch === null || !folded.includes(branch)) continue
    const node = live.nodes[block.key]!
    const own = { ...node.own }
    for (const row of block.rows) {
      const line = at(block, row)
      moved.set(line, block.key)
      const counts = live.rows[line]!
      for (const k of [...PHASES, 'answered'] as const) own[k] += counts[k]
    }
    // Paths not known has no path of its own to say what is open.
    nodes[block.key] = { own, all: block.path === null ? own : node.all }
  }
  const pulses = live.pulses.map((p) => ({
    ...p,
    line: moved.get(p.line) ?? p.line,
  }))
  return { ...live, nodes, pulses }
}
