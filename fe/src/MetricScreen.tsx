// A metric's window (#/metrics/<metric>, fe/briefs/130-node-live-charts.md,
// slice A): the bar (name, ranges, Updated, Live updates), the metric's history
// with its temperature's, read at the pace of the range, and what the window
// does about a failed read and a session that ended.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { Chart, RangePicker, memoryTop } from './NodeHistory.tsx'
import {
  useArrivalFocus,
  useLiveWindow,
  type Ends,
  type Verdict,
} from './LiveWindow.tsx'
import {
  RANGES,
  STEP,
  readHistory,
  readMetrics,
  readNode,
  type HistoryRange,
  type NodeHistoryRead,
  type NodeMetricsSample,
} from './node.ts'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import type { Metric } from './route.ts'
import { Box, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'

/** A temperature's axis top, in °C (NC130.7). */
const TEMPERATURE_TOP = 120

/** The metric's history and its temperature's, always read together. */
type Parts = NodeHistoryRead[]

/** What a pair of reads was. */
function judge(parts: Parts): Verdict {
  if (parts.some((p) => p.kind === 'revoked')) return 'revoked'
  if (parts.some((p) => p.kind === 'ended')) return 'ended'
  if (parts.every((p) => p.kind === 'ok')) return 'ok'
  return parts.some((p) => p.kind === 'ok') ? 'part' : 'none'
}

/** The series a part charts, undefined when it holds none. */
const seriesOf = (part: NodeHistoryRead, name: string) =>
  part.kind === 'ok'
    ? part.history.series.find((s) => s.name === name)
    : undefined

export default function MetricScreen({
  metric,
  ...props
}: Ends & { metric: Metric | null }) {
  return metric === null ? (
    <UnknownMetric />
  ) : (
    <MetricWindow metric={metric} {...props} />
  )
}

function UnknownMetric() {
  useArrivalFocus(true)
  return (
    <>
      <div className="logs-bar metric-bar">
        <PageHeading text={t('metric-unknown-title')} />
      </div>
      <p className="logs-message">{t('metric-unknown')}</p>
      <p>
        <a href="#/">{t('not-found-home')}</a>
      </p>
    </>
  )
}

function MetricWindow({
  metric,
  onSignedOut,
  onRenewed,
}: Ends & { metric: Metric }) {
  const { kind, pci } = metric
  const names = useMemo(
    () =>
      pci === null
        ? [kind, `${kind}-temp`]
        : [`${kind}:${pci}`, `${kind}-temp:${pci}`],
    [kind, pci],
  )
  const memory = kind === 'ram' || kind === 'vram'

  const [card, setCard] = useState<string | null>(null)
  const [sample, setSample] = useState<NodeMetricsSample | null>(null)
  const [range, setRange] = useState<HistoryRange>('1h')
  // The range is read where the read is made, at once after a pick.
  const rangeRef = useRef<HistoryRange>('1h')
  const read = useCallback(
    (poll: boolean): Promise<Parts> =>
      Promise.all(
        names.map((name) => readHistory(rangeRef.current, name, poll)),
      ),
    [names],
  )
  const { view, again, figures, bar, dialog } = useLiveWindow({
    read,
    judge,
    step: STEP[range],
    onSignedOut,
    onRenewed,
  })

  // The card's name and the memory's total, once (NC130.4).
  useEffect(() => {
    if (pci === null) return
    void readNode().then(({ node, ended: gone, revoked }) => {
      if (gone) return onSignedOut(revoked ? 'revoked' : 'ended')
      const at = node?.gpus?.findIndex((gpu) => gpu.pci === pci) ?? -1
      const name = at < 0 ? null : node!.gpus![at]!.name
      setCard(
        at < 0
          ? t('node-usage-gpu-pci', pci)
          : name === null
            ? t('node-gpu-title-unnamed', String(at + 1))
            : t('node-gpu-title', String(at + 1), name),
      )
    })
  }, [pci, onSignedOut])
  useEffect(() => {
    if (!memory) return
    void readMetrics().then((r) => {
      if (r.kind === 'ok') setSample(r.sample)
      else if (r.kind === 'ended' || r.kind === 'revoked') onSignedOut(r.kind)
    })
  }, [memory, onSignedOut])

  const title =
    pci === null
      ? t(kind === 'cpu' ? 'node-usage-cpu' : 'node-usage-ram')
      : card === null
        ? null
        : kind === 'gpu'
          ? t('metric-gpu-use', card)
          : t('metric-gpu-memory', card)
  useArrivalFocus(title !== null)

  /** The charts an answer draws: the skeleton's boxes (NC130.9). */
  const drawn = (parts: Parts) =>
    parts.filter((p, i) => seriesOf(p, names[i]!) !== undefined).length

  function pick(next: HistoryRange) {
    rangeRef.current = next
    setRange(next)
    void again(true)
  }

  if (title === null) return <LoadingText text={t('node-history-loading')} />

  function charts(parts: Parts, alert: boolean) {
    const failed = parts.every((p) => p.kind !== 'ok')
    // A temperature with no series has no chart and no words (NC130.6).
    const empty = parts.every(
      (p, i) => p.kind === 'ok' && seriesOf(p, names[i]!) === undefined,
    )
    const failure = (unavailable: boolean) => (
      <>
        <p role={alert ? 'alert' : undefined}>
          {unavailable ? t('node-usage-unavailable') : t('node-history-failed')}
        </p>
        <ReadAgain onRead={() => again(true).then(focusHeading)} />
      </>
    )
    if (failed) return failure(parts.some((p) => p.kind === 'unavailable'))
    if (empty) return <p>{t('node-history-empty')}</p>
    return parts.map((part, i) => {
      const temperature = i === 1
      if (part.kind !== 'ok')
        return <div key={i}>{failure(part.kind === 'unavailable')}</div>
      const series = seriesOf(part, names[i]!)
      if (series === undefined)
        return temperature ? null : <p key={i}>{t('node-history-empty')}</p>
      const { history } = part
      return (
        <Chart
          key={i}
          points={series.points}
          label={
            temperature
              ? t('metric-temperature')
              : memory
                ? t('node-gpu-memory-label')
                : t('node-gpu-use-label')
          }
          unit={temperature ? 'temperature' : memory ? 'mib' : 'load'}
          axisTop={
            temperature
              ? TEMPERATURE_TOP
              : memory
                ? memoryTop(series.name, series.points, sample)
                : 1000
          }
          range={history.range ?? range}
          step={history.range === null ? history.step : STEP[history.range]}
          className="node-history-chart metric-chart"
          onFigures={figures}
        />
      )
    })
  }

  return (
    <>
      {bar(
        title,
        <RangePicker
          ranges={RANGES}
          range={range}
          onRange={pick}
          className="metric-range"
          legendClass="visually-hidden"
        />,
      )}
      <div className="metric-charts">
        {view.kind === 'loading' ? (
          <Loading
            key={view.n}
            text={t('node-history-loading')}
            shape={
              <div className="metric-skeleton">
                {Array.from(
                  {
                    length: (view.held === null ? 0 : drawn(view.held)) || 2,
                  },
                  (_, i) => (
                    <Box key={i} />
                  ),
                )}
              </div>
            }
          />
        ) : (
          charts(view.data, view.alert)
        )}
      </div>
      {dialog}
    </>
  )
}
