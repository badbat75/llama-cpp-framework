// The tree of the live traffic window (fe/briefs/132-gateway-live-traffic.md,
// slice LT4a): Clients, the Gateway, one block per endpoint and a row per model and
// instance, with the lines behind them. What each row says is GatewayRoutes'
// to work out; the lines' geometry is gatewayLines.ts's.
import { useEffect, useId, useLayoutEffect, useRef } from 'react'
import { nodeLine, rowLine, type Box } from './gatewayLines.ts'
import { Motion } from './gatewayMotion.ts'
import {
  at,
  branchOf,
  foldLive,
  type Counts,
  type Live,
  type Rates,
} from './gatewayTraffic.ts'
import { Icon } from './Icon.tsx'
import { instanceName, type Switching } from './Instances.tsx'
import { instanceHref } from './route.ts'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { t } from './strings.ts'
import { NewTabLink } from './WindowLink.tsx'

export type Row = {
  /** The model, engine and instance: the row's element lives as long. */
  key: string
  model: string
  instance: {
    id: string
    engine: string
    label: string | null
    port: number
    state: string
    service: string | null
    switching: Switching | null
  }
  /** The word is On request, in place of the state's. */
  onRequest: boolean
  reason: string | null
}

export type Block = {
  key: string
  /** The whole endpoint, as a frame's rows name it; null for Paths not known. */
  path: string | null
  /** The endpoint as the heading shows it; null for Paths not known. */
  endpoint: string | null
  /** The gateway answers this endpoint itself. */
  self: boolean
  rows: Row[]
}

/** Draws one line per path node and per row, reusing the elements there, and
 * tells the waves where they run. */
function draw(tree: HTMLElement, svg: SVGSVGElement, motion: Motion) {
  const origin = svg.getBoundingClientRect()
  const box = (el: Element): Box => {
    const r = el.getBoundingClientRect()
    return {
      x: r.left - origin.left,
      y: r.top - origin.top,
      width: r.width,
      height: r.height,
    }
  }
  const clients = box(tree.querySelector(':scope > .gateway-node')!)
  const lines: { key: string; d: string; state: string | null }[] = []
  const add = (d: string, of: Element) =>
    lines.push({
      key: of.getAttribute('data-line')!,
      d,
      state: of.getAttribute('data-state'),
    })
  for (const path of tree.querySelectorAll(':scope > .gateway-path')) {
    const element = path.querySelector(':scope > .gateway-node')!
    const node = box(element)
    add(nodeLine(clients, node), element)
    for (const row of path.querySelectorAll('li.gateway-leaf, li[data-self]'))
      add(rowLine(clients, node, box(row)), row)
  }
  // A waiting or working line goes above the plain ones that share its trunk.
  const rank = [null, 'working', 'waiting']
  lines.sort((a, b) => rank.indexOf(a.state) - rank.indexOf(b.state))
  const drawn = svg.querySelectorAll(':scope > .gateway-line')
  // The waves stand above every plain line.
  const above = svg.querySelector(':scope > :not(.gateway-line)')
  lines.forEach(({ d, state }, i) => {
    let line: Element | undefined = drawn[i]
    if (line === undefined) {
      line = document.createElementNS('http://www.w3.org/2000/svg', 'path')
      line.setAttribute('class', 'gateway-line')
      svg.insertBefore(line, above)
    }
    if (line.getAttribute('d') !== d) line.setAttribute('d', d)
    if (line.getAttribute('data-state') !== state) {
      if (state === null) line.removeAttribute('data-state')
      else line.setAttribute('data-state', state)
    }
  })
  for (const line of Array.from(drawn).slice(lines.length)) line.remove()
  motion.layout(lines)
}

type Kind = 'in' | 'out' | 'working' | 'waiting'

/** The icons of the chips and the legend: the arrows differ in direction, so
 * that colour is never alone. */
const ICONS: Record<Kind, string> = {
  in: 'M3 8h10M9 4l4 4-4 4',
  out: 'M13 8H3M7 4L3 8l4 4',
  working: 'M3 8a5 5 0 1 0 10 0a5 5 0 1 0-10 0M7 8a1 1 0 1 0 2 0a1 1 0 1 0-2 0',
  waiting: 'M5.5 3.5v9M10.5 3.5v9',
}

function TrafficIcon({ kind }: { kind: Kind }) {
  return (
    <svg
      viewBox="0 0 16 16"
      width="16"
      height="16"
      fill="none"
      stroke="currentColor"
      strokeWidth="2.5"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
      focusable="false"
    >
      <path d={ICONS[kind]} />
    </svg>
  )
}

const waiting = (c: Counts) => c.queued + c.held

/** The still line of a row or a path's node (LT132.21). */
const lineState = (c: Counts | undefined) =>
  c === undefined
    ? undefined
    : waiting(c) > 0
      ? 'waiting'
      : c.working > 0
        ? 'working'
        : undefined

/** A text with `{0}`, `{1}`, each value in its place in a `strong`. */
function Strong({ text, values }: { text: string; values: string[] }) {
  return text
    .split(/\{(\d)\}/)
    .map((part, i) =>
      i % 2 === 0 ? part : <strong key={i}>{values[Number(part)]}</strong>,
    )
}

function Serving({ counts }: { counts: Counts }) {
  const n = counts.reading + counts.working + counts.answering
  return (
    <span className={n === 0 ? 'gateway-serving muted' : 'gateway-serving'}>
      <Strong text={t('gateway-traffic-serving')} values={[String(n)]} />
    </span>
  )
}

function Chips({ counts }: { counts: Counts }) {
  const kinds: [Kind, number, string][] = [
    [
      'in',
      counts.receiving + counts.reading,
      t('gateway-traffic-in', String(counts.receiving + counts.reading)),
    ],
    [
      'working',
      counts.working,
      t('gateway-traffic-working', String(counts.working)),
    ],
    [
      'out',
      counts.answering,
      t('gateway-traffic-out', String(counts.answering)),
    ],
    [
      'waiting',
      waiting(counts),
      t('gateway-traffic-waiting', String(waiting(counts))),
    ],
  ]
  const answered = counts.answering === 0 ? counts.answered : 0
  if (answered === 0 && kinds.every(([, n]) => n === 0)) return null
  return (
    <span className="gateway-chips">
      {kinds.map(
        ([kind, n, words]) =>
          n > 0 && (
            <span key={kind} data-kind={kind}>
              <TrafficIcon kind={kind} />
              {words}
            </span>
          ),
      )}
      {answered > 0 && (
        <span className="muted">
          {t('gateway-traffic-answered', String(answered))}
        </span>
      )}
    </span>
  )
}

/** Tokens per second: from 100 a whole number, below one decimal. */
export function rate(n: number) {
  const digits = n >= 100 ? 0 : 1
  return n.toLocaleString(undefined, {
    minimumFractionDigits: digits,
    maximumFractionDigits: digits,
  })
}

/** A figure of the speed's line, an item that wraps whole. */
function Figure({ text, values }: { text: string; values: string[] }) {
  return (
    <span>
      <Strong text={text} values={values} />
    </span>
  )
}

/** The count and speed that fit what the row does (brief 134 LT134.23), else
 * the last answer's speed, labelled (LT132.20). One line high when it has
 * none. */
function Speed({ counts, rates }: { counts?: Counts; rates?: Rates }) {
  let body = null
  let last: string | null = null
  if (counts !== undefined && rates !== undefined) {
    const reading = counts.reading + counts.working > 0
    const answering = counts.answering + counts.working > 0
    const both = reading && answering
    const readingRate = reading ? rates.readingRate : null
    const answeringRate = answering ? rates.answeringRate : null
    const read = reading ? rates.promptRead : null
    const total =
      read !== null && rates.promptTotal !== null && read <= rates.promptTotal
        ? rates.promptTotal
        : null
    let count = null
    if (read !== null && total !== null)
      count = (
        <Figure
          text={
            both
              ? t('gateway-traffic-count-reading-of-short')
              : t('gateway-traffic-count-reading-of')
          }
          values={[read.toLocaleString(), total.toLocaleString()]}
        />
      )
    else if (!both && read !== null && read > 0)
      count = (
        <Figure
          text={t('gateway-traffic-count-reading')}
          values={[read.toLocaleString()]}
        />
      )
    else if (!reading && answering && rates.written)
      count = (
        <Figure
          text={t('gateway-traffic-count-answering')}
          values={[rates.written.toLocaleString()]}
        />
      )
    // Beside a count of its own phase a speed needs no verb.
    const alone =
      count !== null && !both ? (readingRate ?? answeringRate) : null
    const withVerb = count === null || both
    const readingSaid = count === null ? readingRate : null
    const answeringSaid = withVerb ? answeringRate : null
    const before = rates.lastReadingRate
    const after = rates.lastAnsweringRate
    if (count !== null || readingSaid !== null || answeringSaid !== null)
      body = (
        <>
          {count}
          {alone !== null && (
            <Figure
              text={t('gateway-traffic-speed-alone')}
              values={[rate(alone)]}
            />
          )}
          {readingSaid !== null && (
            <Figure
              text={t('gateway-traffic-speed-reading')}
              values={[rate(readingSaid)]}
            />
          )}
          {answeringSaid !== null && (
            <Figure
              text={t('gateway-traffic-speed-answering')}
              values={[rate(answeringSaid)]}
            />
          )}
        </>
      )
    else if (before !== null && after !== null)
      last = t('gateway-traffic-speed-last', rate(before), rate(after))
    else if (before !== null)
      last = t('gateway-traffic-speed-last-read', rate(before))
    else if (after !== null)
      last = t('gateway-traffic-speed-last-answered', rate(after))
  }
  return (
    <span
      className={
        last === null ? 'gateway-leaf-speed' : 'gateway-leaf-speed muted'
      }
    >
      {last ?? body}
    </span>
  )
}

/** The states a folded path counts its rows by, in the order said (brief 135
 * LT135.9); any other state comes after. */
const STATES = [
  'failed',
  'activating',
  'deactivating',
  'active',
  'on-request',
  'inactive',
]

const rank = (state: string) => {
  const i = STATES.indexOf(state)
  return i < 0 ? STATES.length : i
}

function FoldStates({ rows }: { rows: Row[] }) {
  const states = new Map<string, number>()
  for (const row of rows) {
    const state = row.onRequest ? 'on-request' : row.instance.state
    states.set(state, (states.get(state) ?? 0) + 1)
  }
  const notes = rows.filter((row) => row.reason !== null).length
  return (
    <>
      <span className="gateway-fold-states">
        {[...states]
          .sort(([a], [b]) => rank(a) - rank(b))
          .map(([state, n]) => {
            const onRequest = state === 'on-request'
            return (
              <span key={state} data-word={onRequest ? state : undefined}>
                <StateShape state={onRequest ? 'inactive' : state} />
                {t(
                  'gateway-traffic-fold-state',
                  String(n),
                  onRequest
                    ? t('gateway-routes-on-request')
                    : stateLabel(state),
                )}
              </span>
            )
          })}
      </span>
      {notes > 0 && (
        <span className="muted">
          {t('gateway-traffic-fold-notes', String(notes))}
        </span>
      )}
    </>
  )
}

/** A folded path's speeds, each phase apart: the sum over the rows in it, none
 * when one of them has no rate, or a request no row carries is in the phase
 * (LT135.11). */
function FoldSpeed({
  own,
  rows,
}: {
  /** The path's own counts: the requests no row carries. */
  own?: Counts
  rows: { counts?: Counts; rates?: Rates }[]
}) {
  const sum = (
    phase: 'reading' | 'answering',
    key: 'readingRate' | 'answeringRate',
  ) => {
    const of = rows.filter(
      ({ counts }) => counts && counts[phase] + counts.working > 0,
    )
    return (own !== undefined && own[phase] + own.working > 0) ||
      of.length === 0 ||
      of.some(({ rates }) => (rates?.[key] ?? null) === null)
      ? null
      : of.reduce((all, { rates }) => all + rates![key]!, 0)
  }
  const reading = sum('reading', 'readingRate')
  const answering = sum('answering', 'answeringRate')
  if (reading === null && answering === null) return null
  return (
    <span className="gateway-leaf-speed">
      {reading !== null && (
        <Figure
          text={t('gateway-traffic-speed-reading')}
          values={[rate(reading)]}
        />
      )}
      {answering !== null && (
        <Figure
          text={t('gateway-traffic-speed-answering')}
          values={[rate(answering)]}
        />
      )}
    </span>
  )
}

function Leaf({
  line,
  row,
  counts,
  rates,
}: {
  /** The key of the row's line. */
  line: string
  row: Row
  counts?: Counts
  rates?: Rates
}) {
  const { instance } = row
  return (
    <li
      className="gateway-leaf"
      data-line={line}
      data-state={lineState(counts)}
    >
      <span className="gateway-leaf-name mono">{row.model}</span>
      <span
        className="gateway-leaf-state"
        data-word={row.onRequest ? 'on-request' : undefined}
      >
        <StateShape state={row.onRequest ? 'inactive' : instance.state} />
        {row.onRequest
          ? t('gateway-routes-on-request')
          : stateLabel(instance.state)}
      </span>
      {counts && (
        <>
          <Chips counts={counts} />
          <Serving counts={counts} />
        </>
      )}
      <span className="gateway-leaf-who">
        <NewTabLink href={instanceHref(instance.id)}>
          {instanceName(instance)}
        </NewTabLink>{' '}
        {instance.service !== null && (
          <span className="mono muted">{instance.service}</span>
        )}
      </span>
      <Speed counts={counts} rates={rates} />
      {row.reason !== null && (
        <span className="gateway-routes-reason">{row.reason}</span>
      )}
    </li>
  )
}

export default function GatewayTree({
  path,
  blocks,
  live,
  legend,
  motion,
  folded,
  onFold,
}: {
  /** The path the Gateway node shows. */
  path: string
  blocks: Block[]
  /** The frame held, null when there is none. */
  live: Live | null
  /** The legend and the speed note: not against an older gateway. */
  legend: boolean
  /** The Animation switch. */
  motion: boolean
  /** The folded branches (`branchOf`), and a press on one's button. */
  folded: string[]
  onFold: (branch: string) => void
}) {
  const id = useId()
  const tree = useRef<HTMLDivElement>(null)
  const svg = useRef<SVGSVGElement>(null)

  // Where Paths not known holds rows, an empty path says nothing of itself.
  const unknown = blocks.some((block) => block.path === null)

  // New content is drawn before it is painted; a change of size once a frame.
  const shown = live && foldLive(live, blocks, folded)
  const content = JSON.stringify([blocks, shown, folded])
  const waves = useRef<Motion | null>(null)
  useLayoutEffect(() => {
    waves.current = new Motion(svg.current!)
    return () => waves.current!.stop()
  }, [])
  useLayoutEffect(() => {
    draw(tree.current!, svg.current!, waves.current!)
    waves.current!.update(shown, motion)
    // `content` stands for `shown`, which is a new object at every render.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [content, motion])
  useEffect(() => {
    const element = tree.current!
    let frame: number | null = null
    let shown = true
    const later = () => {
      if (!shown || frame !== null) return
      frame = requestAnimationFrame(() => {
        frame = null
        draw(element, svg.current!, waves.current!)
        waves.current!.run()
      })
    }
    const observer =
      typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(later)
    observer?.observe(element)
    if ('fonts' in document) void document.fonts.ready.then(later)
    return () => {
      shown = false
      observer?.disconnect()
      if (frame !== null) cancelAnimationFrame(frame)
    }
  }, [])

  return (
    <>
      {legend && (
        <ul className="gateway-legend" role="list">
          {(
            [
              ['in', t('gateway-traffic-legend-in')],
              ['out', t('gateway-traffic-legend-out')],
              ['working', t('gateway-traffic-legend-working')],
              ['waiting', t('gateway-traffic-legend-waiting')],
            ] as const
          ).map(([kind, words]) => (
            <li key={kind} data-kind={kind}>
              <TrafficIcon kind={kind} />
              {words}
            </li>
          ))}
        </ul>
      )}
      <div className="gateway-board" data-motion={motion ? 'on' : 'off'}>
        <div className="gateway-tree" ref={tree}>
          <svg
            className="gateway-lines"
            aria-hidden="true"
            focusable="false"
            width="100%"
            height="100%"
            ref={svg}
          />
          <div className="gateway-node">
            <b>{t('gateway-traffic-clients')}</b>
          </div>
          <div
            className="gateway-node"
            data-state={
              live && waiting(live.gateway) > 0 ? 'waiting' : undefined
            }
          >
            <b>{t('settings-gateway-title')}</b>{' '}
            <code className="mono">{path}</code>
            {live && <Chips counts={live.gateway} />}
          </div>
          {blocks.map((block, n) => {
            const branch = branchOf(block)
            const closed = branch !== null && folded.includes(branch)
            const node =
              block.path === null && !closed
                ? undefined
                : shown?.nodes[block.key]
            const own = live?.rows[at(block, null)]
            const name =
              block.endpoint === null ? (
                t('gateway-traffic-unknown-paths')
              ) : (
                <code className="mono">{block.endpoint}</code>
              )
            return (
              <div className="gateway-path" key={block.key}>
                <div
                  className="gateway-node"
                  data-line={block.key}
                  data-state={lineState(node?.own)}
                >
                  <h2 id={`${id}-${n}`}>
                    {branch === null ? (
                      name
                    ) : (
                      <button
                        type="button"
                        aria-expanded={!closed}
                        aria-controls={closed ? undefined : `${id}-${n}-rows`}
                        onClick={(e) => {
                          // Safari leaves a clicked button unfocused (LT135.6).
                          e.currentTarget.focus()
                          onFold(branch)
                        }}
                      >
                        {name}
                        <Icon name="chevron-down" />
                      </button>
                    )}
                  </h2>
                  {block.endpoint === null && (
                    <p className="muted">
                      {t('gateway-traffic-unknown-paths-hint')}
                    </p>
                  )}
                  {closed && <FoldStates rows={block.rows} />}
                  {node && !block.self && (
                    <>
                      <Serving counts={node.all} />
                      <Chips counts={node.own} />
                    </>
                  )}
                  {closed && (
                    <FoldSpeed
                      own={live?.nodes[block.key]?.own}
                      rows={block.rows.map((row) => ({
                        counts: live?.rows[at(block, row)],
                        rates: live?.speeds[row.key],
                      }))}
                    />
                  )}
                </div>
                {!closed &&
                  (block.self || block.rows.length > 0 || !unknown) && (
                    <ul
                      id={`${id}-${n}-rows`}
                      role="list"
                      aria-labelledby={`${id}-${n}`}
                    >
                      {block.self ? (
                        <li data-self="" data-line={at(block, null)}>
                          {t('gateway-traffic-self')}
                          {own && <Chips counts={own} />}
                        </li>
                      ) : block.rows.length === 0 ? (
                        <li className="muted">{t('gateway-traffic-none')}</li>
                      ) : (
                        block.rows.map((row) => (
                          <Leaf
                            key={row.key}
                            line={at(block, row)}
                            row={row}
                            counts={live?.rows[at(block, row)]}
                            rates={live?.speeds[row.key]}
                          />
                        ))
                      )}
                    </ul>
                  )}
              </div>
            )
          })}
        </div>
      </div>
      {legend && <p className="muted">{t('gateway-traffic-note-speed')}</p>}
    </>
  )
}
