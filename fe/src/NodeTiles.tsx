// The node page's live tiles (fe/briefs/130-node-live-charts.md, NC130.15 to
// .23): a figure with its temperature over the last 5 minutes of its chart,
// the whole tile the link to the metric's window.
import { memoryTop, r3, runsOf, stepPath, yOf } from './NodeHistory.tsx'
import type {
  NodeHistory,
  NodeMetricsCard,
  NodeMetricsSample,
  NodeSensor,
} from './node.ts'
import { t } from './strings.ts'
import { WindowLink } from './WindowLink.tsx'

/** The 5 minutes history as the tiles draw it. */
export type Charts = Pick<NodeHistory, 'series' | 'step'>

/** A figure, or the muted words that stand for it. */
type Figure = { text: string; muted: boolean }

const figure = (text: string): Figure => ({ text, muted: false })
const words = (text: string): Figure => ({ text, muted: true })

const percent = (permille: number): Figure =>
  figure(t('node-usage-cpu-busy', String(Math.round(permille / 10))))

/** A memory reading, the used figure held within the total (79 NM.2). */
function memoryFigure(totalMib: number, usedMib: number): Figure {
  const used = Math.min(totalMib, Math.max(0, usedMib))
  return figure(t('node-memory-used', String(used), String(totalMib)))
}

/** The temperature beside a figure: an absent sensor is not shown, one that
 * fails is said (NC130.19). */
function temperature({ value, reason }: NodeSensor): Figure | null {
  if (value !== null) return figure(`${Math.round(value)} °C`)
  switch (reason) {
    case 'temperature-no-source':
    case 'card-idle':
    case 'sensor-pending':
      return null
    default:
      return words(t('node-temp-failed'))
  }
}

function busyFigure({ value, reason }: NodeSensor): Figure {
  if (value !== null) return percent(value)
  switch (reason) {
    case 'card-idle':
      return words(t('node-gpu-idle'))
    case 'sensor-pending':
      return words(t('node-sensor-pending'))
    default:
      return words(t('node-gpu-use-read-failed'))
  }
}

/** The average of the series `name` as a filled step line on a fixed scale of
 * 60 points (NC130.20): a gap draws nothing, and with no series the frame is
 * empty. */
function Drawing({
  charts,
  name,
  sample,
}: {
  charts: Charts
  name: string
  sample: NodeMetricsSample
}) {
  const points = charts.series.find((s) => s.name === name)?.points ?? []
  const memory = name === 'ram' || name.startsWith('vram:')
  const top = memory ? memoryTop(name, points, sample) : 1000
  return <Plot points={points} step={charts.step} top={top} />
}

/** The drawing of a live tile: 60 places wide, `top` high; the gateway's speed
 * charts draw with it too (brief 136 LT136.6). */
export function Plot({
  points,
  step,
  top,
}: {
  points: NodeHistory['series'][number]['points']
  step: number
  top: number
}) {
  return (
    <svg
      className="metric-plot"
      viewBox="0 0 60 100"
      preserveAspectRatio="none"
      aria-hidden="true"
      focusable="false"
    >
      {runsOf(points, step).map((run) => {
        if (run.kind !== 'points') return null
        const line = stepPath(
          run.from,
          run.points.map((p) => r3(yOf(p.avg, top))),
        )
        return (
          <g key={run.from}>
            <path
              className="node-history-band"
              d={`${line} V 100 H ${run.from} Z`}
            />
            <path
              className="node-history-avg"
              d={line}
              vectorEffect="non-scaling-stroke"
            />
          </g>
        )
      })}
    </svg>
  )
}

function Tile({
  metric,
  pci,
  card,
  label,
  value,
  temp,
  charts,
  sample,
}: {
  metric: 'cpu' | 'ram' | 'gpu' | 'vram'
  pci?: string
  /** The card's short name, which the link's name starts with. */
  card?: string
  label: string
  value: Figure
  temp: NodeSensor
  charts: Charts
  sample: NodeMetricsSample
}) {
  const path = pci === undefined ? metric : `${metric}/${pci}`
  const beside = temperature(temp)
  return (
    <div className="metric">
      <p className="metric-name">
        <WindowLink
          href={`#/metrics/${path}`}
          target={`private-ai-metric-${path.replace(/[/:.]/g, '-')}`}
        >
          {card !== undefined && (
            <>
              <span className="visually-hidden">{card}</span>{' '}
            </>
          )}
          {label}{' '}
          <span className="visually-hidden">{t('node-chart-history')}</span>
        </WindowLink>
      </p>
      <p className="metric-figures">
        <span className={value.muted ? 'muted' : undefined}>{value.text}</span>
        {beside !== null && (
          <>
            {' '}
            <span className={beside.muted ? 'muted' : undefined}>
              {beside.text}
            </span>
          </>
        )}
      </p>
      <Drawing
        charts={charts}
        name={pci === undefined ? metric : `${metric}:${pci}`}
        sample={sample}
      />
    </div>
  )
}

/** The System section's two tiles: CPU and RAM. */
export function SystemTiles({
  sample,
  charts,
}: {
  sample: NodeMetricsSample
  charts: Charts
}) {
  const { cpu, ram } = sample
  return (
    <div className="metric-grid">
      <Tile
        metric="cpu"
        label={t('node-usage-cpu')}
        value={
          cpu !== null
            ? percent(cpu)
            : words(
                sample.cpuReason === 'cpu-no-baseline'
                  ? t('node-usage-cpu-no-baseline')
                  : t('node-usage-cpu-failed'),
              )
        }
        temp={sample.cpuTempC}
        charts={charts}
        sample={sample}
      />
      <Tile
        metric="ram"
        label={t('node-usage-ram')}
        value={
          ram !== null
            ? memoryFigure(ram.totalMib, ram.usedMib)
            : words(t('node-usage-ram-failed'))
        }
        temp={sample.ramTempC}
        charts={charts}
        sample={sample}
      />
    </div>
  )
}

/** Whether the sample is live for the cards' memory (79 NM.5): in probe mode
 * no card has a Memory tile. */
export function hasMemoryTile(sample: NodeMetricsSample): boolean {
  return sample.gpus.some((card) => card.reading !== null)
}

/** One card's tiles, Use then Memory, none for what has no source; no grid
 * when neither is left (NC130.19). */
export function CardTiles({
  card,
  name,
  sample,
  charts,
}: {
  card: NodeMetricsCard
  name: string
  sample: NodeMetricsSample
  charts: Charts
}) {
  const used = card.busy.reason !== 'busy-no-source'
  const memory =
    hasMemoryTile(sample) &&
    (card.reading !== null || card.reason !== 'memory-no-source')
  if (!used && !memory) return null
  const shared = { pci: card.pci, card: name, charts, sample }
  return (
    <div className="metric-grid">
      {used && (
        <Tile
          {...shared}
          metric="gpu"
          label={t('node-gpu-use-label')}
          value={busyFigure(card.busy)}
          temp={card.tempC}
        />
      )}
      {memory && (
        <Tile
          {...shared}
          metric="vram"
          label={t('node-gpu-memory-label')}
          value={
            card.reading !== null
              ? memoryFigure(card.reading.totalMib, card.reading.usedMib)
              : words(t('node-gpu-memory-read-failed'))
          }
          temp={card.vramTempC}
        />
      )}
    </div>
  )
}
