// The history chart and the range picker (fe/briefs/70-node-metrics.md part B,
// MT.14 and MT.18 to MT.21) of a metric's window
// (fe/briefs/130-node-live-charts.md, NC130.5 to .7); the node page's tiles
// draw with the chart's runs and paths (NC130.20).
import { Fragment, useId, useMemo, useState, type ReactNode } from 'react'
import {
  rangeLabel,
  type HistoryRange,
  type NodeHistoryPoint,
  type NodeMetricsSample,
} from './node.ts'
import { t } from './strings.ts'

/** A point that is not a gap (MT.1): a bucket with its four figures. */
type Point = NonNullable<NodeHistoryPoint>

/** A moment as the page's `shown` writes it (MT.18): medium date, short time. */
export function shown(sec: number): string {
  return new Date(sec * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** The two times under a chart (UL131.5): the time alone at 1 h and 4 h when
 * both moments fall on one local day, else `shown` for both. */
export function ends(
  range: HistoryRange,
  from: number,
  to: number,
): [string, string] {
  const day = (sec: number) => new Date(sec * 1000).toDateString()
  if ((range !== '1h' && range !== '4h') || day(from) !== day(to))
    return [shown(from), shown(to)]
  const time = (sec: number) =>
    new Date(sec * 1000).toLocaleTimeString(undefined, { timeStyle: 'short' })
  return [time(from), time(to)]
}

/** The UTC ISO moment a `time` element carries (MT.18, MT.21). */
export function iso(sec: number): string {
  return new Date(sec * 1000).toISOString()
}

/** One run of a series (MT.19, MT.21): a run of consecutive non-null points,
 * from its first bucket's index, with the points; or a run of null points,
 * with the moments of its first bucket and of its end. A null point carries no
 * `t`, so a gap's moments come from the points around it and the step: its end
 * is the next point's `t`, or, when the series ends in the gap, the last
 * point's `t` plus the run's length and the step once more. A run of nulls
 * with no point on either side is the whole series: it has no samples at all
 * (MT.20) and draws no rows. */
type Run =
  | { kind: 'points'; from: number; points: Point[] }
  | { kind: 'gap'; start: number; end: number }

export function runsOf(points: NodeHistoryPoint[], step: number): Run[] {
  const runs: Run[] = []
  let i = 0
  while (i < points.length) {
    if (points[i] !== null) {
      const from = i
      const drawn: Point[] = []
      while (i < points.length) {
        const p = points[i]
        if (p === null) break
        drawn.push(p)
        i += 1
      }
      runs.push({ kind: 'points', from, points: drawn })
      continue
    }
    const from = i
    let to = i
    while (to + 1 < points.length && points[to + 1] === null) to += 1
    const len = to - from + 1
    const next = to + 1 < points.length ? points[to + 1] : null
    const prev = from > 0 ? points[from - 1] : null
    i = to + 1
    if (next !== null) {
      runs.push({ kind: 'gap', start: next.t - len * step, end: next.t })
    } else if (prev !== null) {
      runs.push({
        kind: 'gap',
        start: prev.t + step,
        end: prev.t + (len + 1) * step,
      })
    }
  }
  return runs
}

/** One row of a chart's Figures table (MT.21): a point, or a gap run with the
 * moments of its first bucket and of its end. */
type Row =
  { kind: 'point'; p: Point } | { kind: 'gap'; start: number; end: number }

/** The y of a value on the plot (MT.19): 100 minus the value over the axis
 * top times 100, clamped to 0..100. */
export function yOf(value: number, top: number): number {
  return Math.min(100, Math.max(0, 100 - (value / top) * 100))
}

/** A path coordinate rounded to a thousandth: the plot is 100 units tall, and
 * a series of 720 points keeps its markup small. */
export function r3(v: number): number {
  return Math.round(v * 1e3) / 1e3
}

/** The step path of one run (MT.19, design choice 6): every bucket is a step
 * across its own width, point i from x i to x i + 1, so a bucket alone between
 * gaps still shows. */
export function stepPath(from: number, ys: number[]): string {
  let d = `M ${from} ${ys[0]} H ${from + 1}`
  for (let j = 1; j < ys.length; j += 1) d += ` V ${ys[j]} H ${from + j + 1}`
  return d
}

/** The band of one run (MT.19): closed, along the maxes and back along the
 * mins, the fill between the two step paths. */
function bandPath(from: number, maxes: number[], mins: number[]): string {
  let d = stepPath(from, maxes)
  d += ` V ${mins[mins.length - 1]}`
  for (let j = maxes.length - 1; j >= 1; j -= 1)
    d += ` H ${from + j} V ${mins[j - 1]}`
  return `${d} H ${from} Z`
}

/** The axis top of a memory series (MT.18): the total of the latest good live
 * sample for the series, else the highest max of the range, and 1 when that is
 * 0. */
export function memoryTop(
  name: string,
  points: NodeHistoryPoint[],
  sample: NodeMetricsSample | null,
): number {
  let live: number | null = null
  if (sample != null) {
    live =
      name === 'ram'
        ? (sample.ram?.totalMib ?? null)
        : (sample.gpus.find((card) => card.pci === name.slice('vram:'.length))
            ?.reading?.totalMib ?? null)
  }
  if (live !== null && live > 0) return live
  let highest = 0
  for (const p of points) if (p !== null && p.max > highest) highest = p.max
  return highest > 0 ? highest : 1
}

function summaryOf(
  kind: ChartUnit,
  avg: string,
  min: string,
  max: string,
): string {
  switch (kind) {
    case 'load':
      return t('node-history-summary-cpu', avg, min, max)
    case 'mib':
      return t('node-history-summary-mib', avg, min, max)
    case 'temperature':
      return t('node-history-summary-temp', avg, min, max)
  }
}

/** What a chart's figures are: a load in per mille shown in per cent, a memory
 * in MiB, or a temperature in °C. */
export type ChartUnit = 'load' | 'mib' | 'temperature'

/** One chart (MT.17 to MT.21): the heading's label, the summary sentence, the
 * drawing and the Figures. The drawing is aria-hidden with the axis labels of
 * MT.18 in the same block: the summary and the table carry every figure it
 * shows (design choice 5). */
export function Chart({
  points,
  label,
  unit: kind,
  axisTop,
  range,
  step,
  className,
  onFigures,
}: {
  points: NodeHistoryPoint[]
  label: string
  unit: ChartUnit
  axisTop: number
  range: HistoryRange
  /** The bucket width the charts draw with (MT.18): the answer's step when its
   * range is none of the picker's five, the tier of the range else. */
  step: number
  className: string
  /** The Figures table opened. */
  onFigures?: () => void
}) {
  const uid = useId()
  const headingId = `${uid}-heading`
  const isLoad = kind === 'load'
  const drawn = points.filter((p): p is Point => p !== null)
  // The runs (MT.19, MT.21) and the drawing's paths (MT.19), memoed on their
  // inputs: the live poll re-renders the page every 5 s and a chart's points,
  // step and axis do not move between history reads.
  const runs = useMemo(() => runsOf(points, step), [points, step])
  const paths = useMemo(
    () =>
      runs.map((run) => {
        if (run.kind !== 'points') return null
        const mins = run.points.map((p) => r3(yOf(p.min, axisTop)))
        const avgs = run.points.map((p) => r3(yOf(p.avg, axisTop)))
        const maxes = run.points.map((p) => r3(yOf(p.max, axisTop)))
        return {
          band: bandPath(run.from, maxes, mins),
          minEdge: stepPath(run.from, mins),
          maxEdge: stepPath(run.from, maxes),
          avg: stepPath(run.from, avgs),
        }
      }),
    [runs, axisTop],
  )
  const unit = isLoad ? '%' : kind === 'mib' ? 'MiB' : '°C'

  // The table's time format (MT.21), built once per range: medium date, and
  // medium time for the two short ranges, short time for the rest. The live
  // poll re-renders the page every 5 s and the rows keep their times.
  const timeFormat = useMemo(
    () =>
      new Intl.DateTimeFormat(undefined, {
        dateStyle: 'medium',
        timeStyle: range === '1h' || range === '4h' ? 'medium' : 'short',
      }),
    [range],
  )
  const timeInTable = (sec: number): string => timeFormat.format(sec * 1000)

  // The summary's three figures (MT.20) and the table's (MT.21): the mean of
  // the points' avg, the lowest min and the highest max, gaps left out, each
  // rounded to a whole per cent, MiB or degree.
  const round = (v: number): string =>
    String(isLoad ? Math.round(v / 10) : Math.round(v))
  let sum = 0
  let lowest = Infinity
  let highest = -Infinity
  for (const p of drawn) {
    sum += p.avg
    if (p.min < lowest) lowest = p.min
    if (p.max > highest) highest = p.max
  }
  const summary =
    drawn.length === 0
      ? ''
      : summaryOf(
          kind,
          round(sum / drawn.length),
          round(lowest),
          round(highest),
        )

  // The table's rows (MT.21), oldest first: one per point, and one per gap run
  // with the run's first bucket and end around its sentence.
  const rows: Row[] = runs.flatMap((run): Row[] =>
    run.kind === 'points'
      ? run.points.map((p) => ({ kind: 'point' as const, p }))
      : [{ kind: 'gap' as const, start: run.start, end: run.end }],
  )
  const [gapBefore, gapAfter] = t('node-history-gap').split('{0}')

  return (
    <section className={className}>
      <h2 id={headingId}>{label}</h2>
      {drawn.length === 0 ? (
        <p className="muted">{t('node-history-no-samples')}</p>
      ) : (
        <>
          <p>{summary}</p>
          <div aria-hidden="true">
            <div className="node-history-plot">
              <span className="node-history-axis-top">
                {isLoad ? '100 %' : `${axisTop} ${unit}`}
              </span>
              <span className="node-history-axis-zero">0</span>
              <svg
                viewBox={`0 0 ${points.length} 100`}
                preserveAspectRatio="none"
              >
                <line
                  className="node-history-rule"
                  x1={0}
                  y1={0}
                  x2={points.length}
                  y2={0}
                  vectorEffect="non-scaling-stroke"
                />
                <line
                  className="node-history-rule"
                  x1={0}
                  y1={100}
                  x2={points.length}
                  y2={100}
                  vectorEffect="non-scaling-stroke"
                />
                {paths.map((path, i) =>
                  path === null ? null : (
                    <Fragment key={i}>
                      <path
                        className="node-history-band"
                        d={path.band}
                        vectorEffect="non-scaling-stroke"
                      />
                      <path
                        className="node-history-edge"
                        d={path.minEdge}
                        vectorEffect="non-scaling-stroke"
                      />
                      <path
                        className="node-history-edge"
                        d={path.maxEdge}
                        vectorEffect="non-scaling-stroke"
                      />
                      <path
                        className="node-history-avg"
                        d={path.avg}
                        vectorEffect="non-scaling-stroke"
                      />
                    </Fragment>
                  ),
                )}
              </svg>
              <div className="node-history-times">
                {(() => {
                  const from = drawn[0].t
                  const to = drawn[drawn.length - 1].t + step
                  const [first, last] = ends(range, from, to)
                  return (
                    <>
                      <time dateTime={iso(from)}>{first}</time>
                      <time dateTime={iso(to)}>{last}</time>
                    </>
                  )
                })()}
              </div>
            </div>
          </div>
          <Figures
            label={label}
            headingId={headingId}
            onFigures={onFigures}
            head={[
              t('node-history-time'),
              t('node-history-min', unit),
              t('node-history-avg', unit),
              t('node-history-max', unit),
            ]}
          >
            {() =>
              rows.map((row, i) =>
                row.kind === 'gap' ? (
                  <tr key={i}>
                    <td>
                      <time dateTime={iso(row.start)}>
                        {timeInTable(row.start)}
                      </time>
                    </td>
                    <td colSpan={3}>
                      {gapBefore}
                      <time dateTime={iso(row.end)}>
                        {timeInTable(row.end)}
                      </time>
                      {gapAfter}
                    </td>
                  </tr>
                ) : (
                  <tr key={i}>
                    <td>
                      <time dateTime={iso(row.p.t)}>
                        {timeInTable(row.p.t)}
                      </time>
                    </td>
                    <td>{round(row.p.min)}</td>
                    <td>{round(row.p.avg)}</td>
                    <td>{round(row.p.max)}</td>
                  </tr>
                ),
              )
            }
          </Figures>
        </>
      )}
    </section>
  )
}

/** A chart's Figures (MT.21): closed until asked for, its rows then. */
export function Figures({
  label,
  headingId,
  head,
  onFigures,
  children,
}: {
  label: string
  /** The chart's h2, which names the table and its box. */
  headingId: string
  head: string[]
  onFigures?: () => void
  children: () => ReactNode
}) {
  const [open, setOpen] = useState(false)
  return (
    <details
      className="node-history-figures"
      onToggle={(e) => {
        setOpen(e.currentTarget.open)
        if (e.currentTarget.open) onFigures?.()
      }}
    >
      <summary>
        {t('node-history-figures')}{' '}
        <span className="visually-hidden">{label}</span>
      </summary>
      {open && (
        <div
          className="table-scroll"
          tabIndex={0}
          role="region"
          aria-labelledby={headingId}
        >
          <table className="node-history-table" aria-labelledby={headingId}>
            <thead>
              <tr>
                {head.map((cell, i) => (
                  <th key={i}>{cell}</th>
                ))}
              </tr>
            </thead>
            <tbody>{children()}</tbody>
          </table>
        </div>
      )}
    </details>
  )
}

/** The ranges as radios, one tab stop (MT.14). */
export function RangePicker<R extends HistoryRange | '1y'>({
  ranges,
  range,
  onRange,
  className,
  legendClass,
}: {
  ranges: readonly R[]
  range: R
  onRange: (range: R) => void
  className: string
  legendClass: string
}) {
  const uid = useId()
  return (
    <fieldset className={className}>
      <legend>
        <span className={legendClass}>{t('node-history-range')}</span>
      </legend>
      <div className="field-control">
        {ranges.map((r) => (
          <label key={r}>
            <input
              type="radio"
              name={uid}
              checked={range === r}
              onChange={() => onRange(r)}
            />
            {rangeLabel(r)}
          </label>
        ))}
      </div>
    </fieldset>
  )
}
