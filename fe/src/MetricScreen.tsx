// A metric's window (#/metrics/<metric>, fe/briefs/130-node-live-charts.md,
// slice A): the bar (name, ranges, Updated, Live updates), the metric's history
// with its temperature's, read at the pace of the range, and what the window
// does about a failed read and a session that ended.
import { useCallback, useEffect, useMemo, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { Icon } from './Icon.tsx'
import { Chart, RangePicker, memoryTop } from './NodeHistory.tsx'
import {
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
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { Box, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'

/** The longest wait before a failed timer read is tried again (NC130.12). */
const RETRY_S = 30
/** A temperature's axis top, in °C (NC130.7). */
const TEMPERATURE_TOP = 120

/** The metric's history and its temperature's, always read together. */
type Parts = NodeHistoryRead[]

type View =
  | { kind: 'loading'; n: number; boxes: number }
  | { kind: 'read'; parts: Parts; alert: boolean }

/** The series a part charts, undefined when it holds none. */
const seriesOf = (part: NodeHistoryRead, name: string) =>
  part.kind === 'ok'
    ? part.history.series.find((s) => s.name === name)
    : undefined

/** Takes the focus to the h1 on arrival, only while nothing else holds it
 * (NC130.3). */
function useArrivalFocus(ready: boolean) {
  useEffect(() => {
    const active = document.activeElement
    if (ready && (active === null || active === document.body)) focusHeading()
  }, [ready])
}

type Props = {
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the window's dialog (NC130.13). */
  onRenewed: (session: Session) => boolean
}

export default function MetricScreen({
  metric,
  ...props
}: Props & { metric: Metric | null }) {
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
}: Props & { metric: Metric }) {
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
  const [view, setView] = useState<View>({ kind: 'loading', n: 0, boxes: 2 })
  const [live, setLive] = useState(true)
  const [visible, setVisible] = useState(
    () => document.visibilityState !== 'hidden',
  )
  // When the last read answered, well or not, and the last good one did.
  const [answeredAt, setAnsweredAt] = useState<number | null>(null)
  const [goodAt, setGoodAt] = useState<number | null>(null)
  const [lost, setLost] = useState(false)
  const [ended, setEnded] = useState(false)
  const [paused, setPaused] = useState(false)
  const signIn = useSignInDialog('session-sign-in')

  // The read's number (a late answer is dropped), and the one in flight.
  const seq = useRef(0)
  const busy = useRef<number | null>(null)
  const rangeRef = useRef<HistoryRange>('1h')
  const liveRef = useRef(true)
  // The answers of the charts on screen, or behind the skeleton.
  const held = useRef<Parts | null>(null)

  /** Both reads; null when a newer pair started before these answered. */
  const read = useCallback(
    async (poll: boolean): Promise<Parts | null> => {
      const n = ++seq.current
      busy.current = n
      const parts = await Promise.all(
        names.map((name) => readHistory(rangeRef.current, name, poll)),
      )
      if (n !== seq.current) return null
      busy.current = null
      return parts
    },
    [names],
  )

  const show = useCallback((parts: Parts, alert: boolean) => {
    const charts = parts.some((p) => p.kind === 'ok')
    held.current = charts ? parts : null
    setView({ kind: 'read', parts, alert })
    if (charts) {
      setGoodAt(Date.now())
      setEnded(false)
    }
    setLost(false)
  }, [])

  /** A read at arrival or after the user's act, over the skeleton. */
  const load = useCallback(
    (alert: boolean): Promise<void> =>
      read(false).then((parts) => {
        if (parts === null) return
        setAnsweredAt(Date.now())
        if (parts.some((p) => p.kind === 'revoked')) onSignedOut('revoked')
        else if (parts.some((p) => p.kind === 'ended')) {
          // Charts held are kept; with none there is only the sign-in page.
          if (held.current === null) return onSignedOut('ended')
          setEnded(true)
          setView({ kind: 'read', parts: held.current, alert: false })
        } else show(parts, alert)
      }),
    [read, show, onSignedOut],
  )

  /** A read that changes the charts in place, one pair at a time. `timed` is
   * the timer's, dropped when the switch went Off meanwhile. */
  const refresh = useCallback(
    async (poll: boolean, timed: boolean): Promise<void> => {
      if (busy.current !== null) return
      const parts = await read(poll)
      if (parts === null || (timed && !liveRef.current)) return
      setAnsweredAt(Date.now())
      if (parts.some((p) => p.kind === 'revoked')) onSignedOut('revoked')
      else if (parts.some((p) => p.kind === 'ended')) setEnded(true)
      else if (parts.every((p) => p.kind === 'ok')) show(parts, false)
      else setLost(true)
    },
    [read, show, onSignedOut],
  )

  useEffect(() => {
    void load(false)
  }, [load])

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

  // The timer (NC130.10, .12): only over charts that were all read, the
  // range's step after the last answer. `due` is that moment, null while none
  // is wanted.
  const steady =
    view.kind === 'read' && view.parts.every((p) => p.kind === 'ok')
  const step = STEP[range]
  const due =
    !live || ended || !steady || answeredAt === null
      ? null
      : answeredAt + (lost ? Math.min(RETRY_S, step) : step) * 1000
  useEffect(() => {
    if (!visible || due === null) return
    const timer = setTimeout(
      () => void refresh(true, true),
      Math.max(0, due - Date.now()),
    )
    return () => clearTimeout(timer)
  }, [visible, due, refresh])

  useEffect(() => {
    // Back to the window: one read at once if a step has passed, and one try
    // for a session that ended.
    const seen = () => {
      const now = document.visibilityState !== 'hidden'
      setVisible(now)
      if (now && (ended || (due !== null && due <= Date.now())))
        void refresh(true, !ended)
    }
    const focused = () => {
      if (ended) void refresh(true, false)
    }
    document.addEventListener('visibilitychange', seen)
    window.addEventListener('focus', focused)
    return () => {
      document.removeEventListener('visibilitychange', seen)
      window.removeEventListener('focus', focused)
    }
  }, [ended, due, refresh])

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

  /** Both reads again, over the skeleton. */
  function again(alert: boolean): Promise<void> {
    const boxes = held.current === null ? 0 : drawn(held.current)
    setView({ kind: 'loading', n: seq.current + 1, boxes: boxes || 2 })
    setLost(false)
    return load(alert)
  }

  function pick(next: HistoryRange) {
    rangeRef.current = next
    setRange(next)
    void again(true)
  }

  function toggle(on: boolean) {
    liveRef.current = on
    setLive(on)
    setPaused(false)
    if (on && steady) void refresh(true, false)
  }

  /** The Figures' rows would move under the reader (NC130.11). */
  function figures() {
    if (!liveRef.current) return
    liveRef.current = false
    setLive(false)
    setPaused(true)
  }

  function signedInAgain(session: Session) {
    flushSync(() => {
      onRenewed(session)
      setEnded(false)
    })
    signIn.close()
    focusHeading()
    void refresh(false, false)
  }

  if (title === null) return <LoadingText text={t('node-history-loading')} />

  const strip = ended
    ? t('metric-session-ended')
    : lost && goodAt !== null
      ? t('metric-lost', clock(goodAt))
      : ''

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
      <div className="logs-bar metric-bar">
        <PageHeading text={title} title={title} />
        <RangePicker
          range={range}
          onRange={pick}
          className="metric-range"
          legendClass="visually-hidden"
        />
        {goodAt !== null && (
          <p className="metric-updated">
            {t('node-usage-updated', clock(goodAt))}
          </p>
        )}
        <span className="check">
          <label htmlFor="metric-live">{t('node-usage-live')}</label>
          <input
            type="checkbox"
            role="switch"
            id="metric-live"
            checked={live}
            onChange={(e) => toggle(e.target.checked)}
          />
          <span aria-hidden="true">
            {live ? t('node-usage-live-on') : t('node-usage-live-off')}
          </span>
        </span>
      </div>
      <p className="visually-hidden" role="status">
        {paused ? t('metric-figures-paused') : ''}
      </p>
      <div className="logs-strip">
        <span role="status">
          {strip !== '' && (
            <>
              <Icon name="triangle-alert" />
              {strip}
            </>
          )}
        </span>
        {ended && (
          <button
            type="button"
            id="session-sign-in"
            className="secondary"
            onClick={signIn.open}
          >
            {t('session-sign-in')}
          </button>
        )}
      </div>
      <div className="metric-charts">
        {view.kind === 'loading' ? (
          <Loading
            key={view.n}
            text={t('node-history-loading')}
            shape={
              <div className="metric-skeleton">
                {Array.from({ length: view.boxes }, (_, i) => (
                  <Box key={i} />
                ))}
              </div>
            }
          />
        ) : (
          charts(view.parts, view.alert)
        )}
      </div>
      {signIn.asking && (
        <SignInDialog
          onSignedIn={signedInAgain}
          onClose={() => signIn.close()}
        />
      )}
    </>
  )
}

/** A moment as the Updated line writes it (MT.12). */
function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { timeStyle: 'medium' })
}
