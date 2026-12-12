// The node page's Usage history section (fe/briefs/70-node-metrics.md part B,
// MT.14 to MT.25): a range picker and one chart per series of
// GET /api/node/metrics/history. The page owns the reads and the range (MT.2,
// MT.13, MT.15): the section shows the view the page holds and reports a range
// change and its own Read again. A chart is a `section` whose `h3` is the
// series' label (MT.17); the summary, the drawing and the Figures (MT.18 to
// MT.21) join it there.
import {
  Fragment,
  useId,
  useMemo,
  useRef,
  useState,
  type RefObject,
} from 'react'
import { ReadAgain } from './ReadAgain.tsx'
import { Box, Loading } from './Skeleton.tsx'
import type {
  NodeGpu,
  NodeHistoryPoint,
  NodeHistorySeries,
  NodeMetricsSample,
} from './node.ts'
import { t } from './strings.ts'

/** The five ranges the picker offers, in the order it shows them (MT.14). */
const RANGES = ['1h', '4h', '24h', '7d', '30d'] as const

/** One of the five ranges (MT.14). */
export type HistoryRange = (typeof RANGES)[number]

/** The bucket width in seconds each range draws with (brief 70 section 0):
 * every range is one tier, so the checked range names it. */
const STEP: Record<HistoryRange, number> = {
  '1h': 5,
  '4h': 20,
  '24h': 120,
  '7d': 900,
  '30d': 3600,
}

/** The section's view (MT.14 to MT.25): the read the section shows. `loading`
 * carries the read's number, which keys the skeleton so its 300 ms wait starts
 * with every read, and the skeleton boxes' count: one per series of the last
 * answer, two at arrival (MT.16). `ok` carries the series, the range the
 * answer named, null when it named none of the five, and the answer's step:
 * the charts draw the answer's buckets and tell their times in the answer's
 * figures, drawing with the answer's step when the range is none of the five.
 * `failed` says whether the failure followed a range change or the section's
 * Read again, which makes it an alert (MT.23). */
export type HistoryView =
  | { kind: 'loading'; n: number; boxes: number }
  | {
      kind: 'ok'
      series: NodeHistorySeries[]
      range: HistoryRange | null
      step: number
    }
  | { kind: 'failed'; alert: boolean }
  | { kind: 'unavailable' }

/** The series the section charts (MT.17): `cpu`, `ram` and the cards' `vram`
 * series; any other name is left out. */
function kept(series: NodeHistorySeries[]): NodeHistorySeries[] {
  return series.filter(
    (s) => s.name === 'cpu' || s.name === 'ram' || s.name.startsWith('vram:'),
  )
}

/** A chart's heading (MT.17): the CPU and RAM labels, and for a card's series
 * the card's label as the Usage section's GPU rows give it (MT.6): numbered as
 * the node's GPU row with that PCI address, named by its name and its address,
 * or the plain address when no GPU row has it. */
function chartLabel(name: string, gpus: NodeGpu[] | null): string {
  if (name === 'cpu') return t('node-usage-cpu')
  if (name === 'ram') return t('node-usage-ram')
  const pci = name.slice('vram:'.length)
  const at = gpus?.findIndex((gpu) => gpu.pci === pci) ?? -1
  const named = at >= 0 && gpus != null ? gpus[at] : null
  const number = String(at + 1)
  if (named === null) return t('node-usage-gpu-pci', pci)
  return named.name !== null
    ? t('node-gpu-memory-host', number, named.name, pci)
    : t('node-gpu-memory-host-unnamed', number, pci)
}

/** The picker's words for one range (MT.14). */
function rangeLabel(range: HistoryRange): string {
  switch (range) {
    case '1h':
      return t('node-history-range-1h')
    case '4h':
      return t('node-history-range-4h')
    case '24h':
      return t('node-history-range-24h')
    case '7d':
      return t('node-history-range-7d')
    case '30d':
      return t('node-history-range-30d')
  }
}

/** A point that is not a gap (MT.1): a bucket with its four figures. */
type Point = NonNullable<NodeHistoryPoint>

/** A moment as the page's `shown` writes it (MT.18): medium date, short time. */
function shown(sec: number): string {
  return new Date(sec * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** The UTC ISO moment a `time` element carries (MT.18, MT.21). */
function iso(sec: number): string {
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

function runsOf(points: NodeHistoryPoint[], step: number): Run[] {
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
function yOf(value: number, top: number): number {
  return Math.min(100, Math.max(0, 100 - (value / top) * 100))
}

/** A path coordinate rounded to a thousandth: the plot is 100 units tall, and
 * a series of 720 points keeps its markup small. */
function r3(v: number): number {
  return Math.round(v * 1e3) / 1e3
}

/** The step path of one run (MT.19, design choice 6): every bucket is a step
 * across its own width, point i from x i to x i + 1, so a bucket alone between
 * gaps still shows. */
function stepPath(from: number, ys: number[]): string {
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
function memoryTop(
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

/** One chart (MT.17 to MT.21): the h3's label, the summary sentence, the
 * drawing and the Figures, in a grid item of MT.26. The drawing is aria-hidden
 * with the axis labels of MT.18 in the same block: the summary and the table
 * carry every figure it shows (design choice 5). */
function Chart({
  series,
  gpus,
  range,
  step,
  sample,
}: {
  series: NodeHistorySeries
  gpus: NodeGpu[] | null
  range: HistoryRange
  /** The bucket width the charts draw with (MT.18): the answer's step when its
   * range is none of the picker's five, the tier of the range else. */
  step: number
  sample: NodeMetricsSample | null
}) {
  const uid = useId()
  const headingId = `${uid}-heading`
  const [open, setOpen] = useState(false)
  const points = series.points
  const isCpu = series.name === 'cpu'
  const label = chartLabel(series.name, gpus)
  const drawn = points.filter((p): p is Point => p !== null)
  // The runs (MT.19, MT.21) and the drawing's paths (MT.19), memoed on their
  // inputs: the live poll re-renders the page every 5 s and a chart's points,
  // step and axis do not move between history reads.
  const runs = useMemo(() => runsOf(points, step), [points, step])
  // The CPU's figures are per mille (brief 70 section 0), so its axis tops at
  // 1000 per mille, the 100 % the label shows; the memory series top at their
  // totals (MT.18).
  const axisTop = isCpu ? 1000 : memoryTop(series.name, points, sample)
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
  const unit = isCpu ? '%' : 'MiB'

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
  // rounded to a whole per cent for the CPU and a whole MiB for the memory.
  const round = (v: number): string =>
    String(isCpu ? Math.round(v / 10) : Math.round(v))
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
      : isCpu
        ? t(
            'node-history-summary-cpu',
            round(sum / drawn.length),
            round(lowest),
            round(highest),
          )
        : t(
            'node-history-summary-mib',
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
    <section className="node-history-chart">
      <h3 id={headingId}>{label}</h3>
      {drawn.length === 0 ? (
        <p className="muted">{t('node-history-no-samples')}</p>
      ) : (
        <>
          <p>{summary}</p>
          <div aria-hidden="true">
            <div className="node-history-plot">
              <span className="node-history-axis-top">
                {isCpu ? '100 %' : `${axisTop} MiB`}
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
                <time dateTime={iso(drawn[0].t)}>{shown(drawn[0].t)}</time>
                <time dateTime={iso(drawn[drawn.length - 1].t + step)}>
                  {shown(drawn[drawn.length - 1].t + step)}
                </time>
              </div>
            </div>
          </div>
          <details
            className="node-history-figures"
            onToggle={(e) => setOpen(e.currentTarget.open)}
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
                <table
                  className="node-history-table"
                  aria-labelledby={headingId}
                >
                  <thead>
                    <tr>
                      <th>{t('node-history-time')}</th>
                      <th>{t('node-history-min', unit)}</th>
                      <th>{t('node-history-avg', unit)}</th>
                      <th>{t('node-history-max', unit)}</th>
                    </tr>
                  </thead>
                  <tbody>
                    {rows.map((row, i) =>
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
                    )}
                  </tbody>
                </table>
              </div>
            )}
          </details>
        </>
      )}
    </section>
  )
}

/**
 * The Usage history section (MT.14): the h2, the range picker, and the state's
 * own words under them: the loading status with the skeleton boxes 300 ms in
 * (MT.16), the empty sentence (MT.22), the failure with Read again (MT.23), or
 * the charts (MT.17 onward). `unavailable` leaves the section out entirely, the
 * h2 included (MT.24). The section is skipped by Copy this page (MT.13), and
 * the radios are one tab stop.
 */
export default function NodeHistory({
  view,
  range,
  gpus,
  sample,
  onRange,
  onReadAgain,
  sectionRef,
}: {
  view: HistoryView
  range: HistoryRange
  /** The node's GPU rows, null when the manager did not answer (MT.17). */
  gpus: NodeGpu[] | null
  /** The latest live sample (MT.18): a memory chart's axis tops at the total
   * of the RAM and of each card it names. Absent, or a reading with no total:
   * the axis tops at the highest max of the range. */
  sample?: NodeMetricsSample | null
  /** The range picker's change: the history reads with it (MT.15). */
  onRange: (range: HistoryRange) => void
  /** The section's Read again: the history alone (MT.23). */
  onReadAgain: () => Promise<void>
  /** The section's element, for the focus its unavailability takes (MT.24). */
  sectionRef: RefObject<HTMLElement | null>
}) {
  const uid = useId()
  const headingRef = useRef<HTMLHeadingElement>(null)
  if (view.kind === 'unavailable') return null
  const charts = view.kind === 'ok' ? kept(view.series) : []
  // The section's Read again (M6B1 review): the button goes with the failed
  // view as the read starts, so the focus moves to the section's h2 before the
  // read runs. MT.24's check then sees the focus in the section and moves it on
  // to the page's h1 should the history go unavailable; an answer that stays
  // leaves it on the h2.
  const readAgain = (): Promise<void> => {
    headingRef.current?.focus()
    return onReadAgain()
  }
  return (
    <section ref={sectionRef} data-copy="skip">
      <h2 ref={headingRef} tabIndex={-1}>
        {t('node-history-title')}
      </h2>
      <fieldset className="field">
        <legend>
          <span className="field-label">{t('node-history-range')}</span>
        </legend>
        <div className="field-control">
          {RANGES.map((r) => (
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
      <div>
        {view.kind === 'loading' && (
          <Loading
            key={view.n}
            text={t('node-history-loading')}
            shape={
              <div className="node-history-grid">
                {Array.from({ length: view.boxes }, (_, i) => (
                  <Box key={i} />
                ))}
              </div>
            }
          />
        )}
        {view.kind === 'ok' && charts.length === 0 && (
          <p>{t('node-history-empty')}</p>
        )}
        {view.kind === 'ok' && charts.length > 0 && (
          <div className="node-history-grid">
            {charts.map((s, i) => (
              <Chart
                key={`${s.name}:${i}`}
                series={s}
                gpus={gpus}
                range={view.range ?? range}
                step={view.range === null ? view.step : STEP[view.range]}
                sample={sample ?? null}
              />
            ))}
          </div>
        )}
        {view.kind === 'failed' && (
          <>
            <p role={view.alert ? 'alert' : undefined}>
              {t('node-history-failed')}
            </p>
            <ReadAgain onRead={readAgain} />
          </>
        )}
      </div>
    </section>
  )
}
