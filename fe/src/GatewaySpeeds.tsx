// The live speed charts above the traffic window's tree (fe/briefs/136-speed-charts.md,
// slice SH8a): each configuration's prefill and generation speed over the last
// 5 minutes, from `GET /api/gateway/speeds?range=5m`.
import { memo } from 'react'
import { isRecord } from './api.ts'
import { rate } from './GatewayTree.tsx'
import { instanceName } from './Instances.tsx'
import { Plot } from './NodeTiles.tsx'
import { t } from './strings.ts'
import { WindowLink } from './WindowLink.tsx'

type Point = { t: number; rate: number } | null

export type ConfigSpeeds = {
  config: string
  name: string
  instances: string[]
  prefill: Point[]
  generation: Point[]
}

/** What the last reads of the speeds said: the answer held, how the newest
 * read ended, and what it was before a failure. */
export type SpeedsRead = {
  status: 'pending' | 'good' | 'unsupported' | 'failed'
  before: 'pending' | 'good' | 'unsupported'
  data: ConfigSpeeds[]
}

export const NO_SPEEDS: SpeedsRead = {
  status: 'pending',
  before: 'pending',
  data: [],
}

/** A place with no number for a rate draws nothing. */
const pointIn = (v: unknown): Point =>
  isRecord(v) && typeof v.t === 'number' && Number.isFinite(v.rate)
    ? { t: v.t, rate: v.rate as number }
    : null

/** The answer's configurations, null for a body of another shape. */
export function speedsIn(body: unknown): ConfigSpeeds[] | null {
  if (!isRecord(body) || !Array.isArray(body.configurations)) return null
  const out: ConfigSpeeds[] = []
  for (const c of body.configurations as unknown[]) {
    if (
      !isRecord(c) ||
      typeof c.config !== 'string' ||
      typeof c.name !== 'string' ||
      !Array.isArray(c.instances) ||
      !Array.isArray(c.prefill) ||
      !Array.isArray(c.generation)
    )
      return null
    out.push({
      config: c.config,
      name: c.name,
      instances: c.instances.filter((i) => typeof i === 'string'),
      prefill: c.prefill.map(pointIn),
      generation: c.generation.map(pointIn),
    })
  }
  return out
}

/** The smallest of 1, 1.5, 2, 3, 5, 7.5 times a power of ten that is not below
 * the highest point, 10 at least (LT136.7). */
export function scaleTop(highest: number) {
  const value = Math.max(10, highest)
  const power = 10 ** Math.floor(Math.log10(value))
  return [1, 1.5, 2, 3, 5, 7.5, 10]
    .map((n) => n * power)
    .find((n) => n >= value)!
}

type RouteInstance = {
  id: string
  config: string | null
  engine: string
  label: string | null
  port: number
  state: string
  endpoints: string[] | null
}
type RoutePaths = {
  models: { name: string; instances: RouteInstance[] }[]
}[]

type SpeedRow = {
  config: string
  name: string
  instances: string
  speeds: ConfigSpeeds | undefined
}

const writesText = (i: RouteInstance) =>
  i.state === 'active' &&
  i.endpoints?.some(
    (e) => e === '/v1/chat/completions' || e === '/v1/completions',
  ) === true

/** One row a configuration that writes text now or has a point, by name then
 * id (LT136.2). */
function rowsOf(paths: RoutePaths, data: ConfigSpeeds[]): SpeedRow[] {
  const known = new Map<string, RouteInstance>()
  const routed = new Map<
    string,
    { name: string; ids: Set<string>; live: boolean }
  >()
  for (const model of paths.flatMap((p) => p.models))
    for (const i of model.instances) {
      known.set(i.id, i)
      if (i.config === null) continue
      const one = routed.get(i.config) ?? {
        name: model.name,
        ids: new Set<string>(),
        live: false,
      }
      one.ids.add(i.id)
      one.live ||= writesText(i)
      routed.set(i.config, one)
    }
  const nameOf = (id: string) => {
    const i = known.get(id)
    return i === undefined ? id : instanceName(i)
  }
  const recent = new Map(
    data
      .filter((c) => [...c.prefill, ...c.generation].some((p) => p !== null))
      .map((c) => [c.config, c]),
  )
  return [...new Set([...routed.keys(), ...recent.keys()])]
    .flatMap((config) => {
      const route = routed.get(config)
      const speeds = data.find((c) => c.config === config)
      if (!route?.live && !recent.has(config)) return []
      return [
        {
          config,
          name: route?.name ?? speeds!.name,
          instances: [...(route?.ids ?? speeds!.instances)]
            .map(nameOf)
            .join(', '),
          speeds,
        },
      ]
    })
    .sort(
      (a, b) =>
        a.name.localeCompare(b.name, undefined, {
          sensitivity: 'base',
          numeric: true,
        }) || a.config.localeCompare(b.config),
    )
}

/** The newest point of the last two places (the last is still filling), else
 * the newest of all, else none (LT136.5). */
function Figure({ points }: { points: Point[] }) {
  const now = points.slice(-2).findLast((p) => p !== null)
  if (now) {
    const [before, after] = t('speeds-figure').split('{0}')
    return (
      <span>
        {before}
        <strong>{rate(now.rate)}</strong>
        {after}
      </span>
    )
  }
  const last = points.findLast((p) => p !== null)
  return (
    <span className="muted">
      {last
        ? t('speeds-figure-last', rate(last.rate))
        : t('speeds-figure-none')}
    </span>
  )
}

function Tile({
  label,
  points,
  figures,
}: {
  label: string
  points: Point[]
  figures: boolean
}) {
  const drawn = points.map(
    (p) => p && { t: p.t, avg: p.rate, min: p.rate, max: p.rate },
  )
  const rates = points.flatMap((p) => (p === null ? [] : [p.rate]))
  const top = scaleTop(Math.max(0, ...rates))
  return (
    <div className="speed-tile">
      <p>
        <span>{label}</span>{' '}
        <span>{figures && <Figure points={points} />}</span>{' '}
        {rates.length > 0 && (
          <span className="muted" aria-hidden="true">
            {`0\u2013${top.toLocaleString()}`}
          </span>
        )}
      </p>
      <Plot points={drawn} step={5} top={top} />
    </div>
  )
}

/** The link to the history of every configuration (LT136.9). */
export function SpeedsLink() {
  return (
    <WindowLink
      className="instance-show-log"
      href="#/speeds"
      target="private-ai-speeds"
      height={860}
    >
      {t('speeds-history')}
    </WindowLink>
  )
}

function GatewaySpeeds({
  paths,
  read,
  live,
  held,
}: {
  paths: RoutePaths
  read: SpeedsRead
  /** Figures are said: the updates are on and the session is. */
  live: boolean
  /** The strip already says this fault: the note stays (LT136.11). */
  held: boolean
}) {
  const status = read.status === 'failed' && held ? read.before : read.status
  const unsupported =
    read.status === 'unsupported' ||
    (read.status === 'failed' && read.before === 'unsupported')
  const rows = unsupported ? [] : rowsOf(paths, read.data)
  const note =
    status === 'failed'
      ? t('speeds-live-failed')
      : status === 'unsupported'
        ? t('speeds-live-unsupported')
        : status === 'good' && rows.length === 0
          ? t('speeds-live-none')
          : t('speeds-live-note')
  return (
    <section id="gateway-speeds" className="gateway-speeds">
      <div className="speeds-head">
        <h2 id="gateway-speeds-title">{t('speeds-title')}</h2>
        <SpeedsLink />
      </div>
      {rows.length > 0 && (
        <ul
          className="plain speed-list"
          role="list"
          aria-labelledby="gateway-speeds-title"
        >
          {rows.map((row) => (
            <li key={row.config} className="speed metric">
              <p className="speed-name mono">
                <WindowLink
                  href={`#/speeds/${row.config}`}
                  target={`private-ai-speeds-${row.config}`}
                  height={860}
                >
                  <span>{row.name}</span>{' '}
                  <span className="visually-hidden">
                    {t('speeds-history-of', row.instances)}
                  </span>
                </WindowLink>
              </p>
              <p className="muted">{row.instances}</p>
              <div className="speed-charts">
                <Tile
                  label={t('speeds-prefill')}
                  points={row.speeds?.prefill ?? []}
                  figures={live && read.status === 'good'}
                />
                <Tile
                  label={t('speeds-generation')}
                  points={row.speeds?.generation ?? []}
                  figures={live && read.status === 'good'}
                />
              </div>
            </li>
          ))}
        </ul>
      )}
      <p className="muted" id="gateway-speeds-note">
        {note}
      </p>
    </section>
  )
}

// A traffic frame renders the window again; these rows change with a read.
export default memo(GatewaySpeeds)
