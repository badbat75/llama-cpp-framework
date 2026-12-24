// The live speed charts (fe/briefs/136-speed-charts.md, placed by
// fe/briefs/138-speeds-placement.md): each configuration's prefill and
// generation speed over the last 5 minutes, from
// `GET /api/gateway/speeds?range=5m`, on the node page and, for one instance,
// on its page.
import { useEffect, useId, useRef, useState, type ReactNode } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { rate } from './GatewayTree.tsx'
import { Icon } from './Icon.tsx'
import { instanceName, type Instance } from './Instances.tsx'
import { Plot } from './NodeTiles.tsx'
import { focusHeading } from './ReadAgain.tsx'
import { Line } from './Skeleton.tsx'
import { t } from './strings.ts'
import { WindowLink } from './WindowLink.tsx'

type Point = { t: number; rate: number } | null

export type ConfigSpeeds = {
  config: string
  name: string
  engine: string
  instances: string[]
  /** The instances whose newest run serves it. */
  current: string[]
  use: string | null
  prefill: Point[]
  generation: Point[]
}

export type SpeedsAnswer = {
  configurations: ConfigSpeeds[]
  /** The instances whose log does not give their speeds. */
  unread: string[]
  /** The answer says who serves what, so a silence about an instance means
   * something. */
  accounted: boolean
}

const NO_ANSWER: SpeedsAnswer = {
  configurations: [],
  unread: [],
  accounted: false,
}

/** What the last reads of the speeds said: the answer held, how the newest
 * read ended, and when the last good one did. */
export type SpeedsRead = {
  status: 'pending' | 'good' | 'unavailable' | 'failed'
  data: SpeedsAnswer
  at: Date | null
}

export const NO_SPEEDS: SpeedsRead = {
  status: 'pending',
  data: NO_ANSWER,
  at: null,
}

export type SpeedsOutcome =
  | { kind: 'ok'; data: SpeedsAnswer }
  | { kind: 'unavailable' | 'failed' | 'ended' | 'revoked' }

/** A read of the last 5 minutes, of one instance when `instance` says so. */
export async function fetchSpeeds(instance?: string): Promise<SpeedsOutcome> {
  try {
    const only =
      instance === undefined ? '' : `&instance=${encodeURIComponent(instance)}`
    const reply = await call(`/api/gateway/speeds?range=5m${only}&poll=1`)
    if (sessionEnded(reply)) return { kind: 'ended' }
    if (sessionRevoked(reply)) return { kind: 'revoked' }
    if (
      reply.status === 503 &&
      apiError(reply.body)?.key === 'metrics-unavailable'
    )
      return { kind: 'unavailable' }
    const data = reply.ok ? speedsIn(reply.body) : null
    return data === null ? { kind: 'failed' } : { kind: 'ok', data }
  } catch {
    return { kind: 'failed' }
  }
}

/** The state after a read: a failed one keeps the drawings held. So does a 401
 * or 403 on an instance's page, which signs nobody out (SP138.20). */
export function nextSpeeds(now: SpeedsRead, got: SpeedsOutcome): SpeedsRead {
  if (got.kind === 'ok')
    return { status: 'good', data: got.data, at: new Date() }
  if (got.kind === 'unavailable')
    return { status: 'unavailable', data: NO_ANSWER, at: null }
  return { ...now, status: 'failed' }
}

/** A place with no number for a rate draws nothing. */
const pointIn = (v: unknown): Point =>
  isRecord(v) && typeof v.t === 'number' && Number.isFinite(v.rate)
    ? { t: v.t, rate: v.rate as number }
    : null

const strings = (v: unknown): string[] =>
  Array.isArray(v) ? v.filter((i) => typeof i === 'string') : []

/** The answer, null for a body of another shape. */
function speedsIn(body: unknown): SpeedsAnswer | null {
  if (!isRecord(body) || !Array.isArray(body.configurations)) return null
  const out: ConfigSpeeds[] = []
  let accounted = Array.isArray(body.unread)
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
    accounted &&= Array.isArray(c.current)
    out.push({
      config: c.config,
      name: c.name,
      engine: typeof c.engine === 'string' ? c.engine : '',
      instances: strings(c.instances),
      current: strings(c.current),
      use: typeof c.use === 'string' ? c.use : null,
      prefill: c.prefill.map(pointIn),
      generation: c.generation.map(pointIn),
    })
  }
  return { configurations: out, unread: strings(body.unread), accounted }
}

/** The active instances whose speeds are not counted yet: in no
 * configuration's `current`, and not unread (SP138.23). */
export function notCounted(
  { configurations, unread, accounted }: SpeedsAnswer,
  instances: Instance[],
): Instance[] {
  if (!accounted) return []
  const current = new Set(configurations.flatMap((c) => c.current))
  return instances.filter(
    (i) => i.state === 'active' && !current.has(i.id) && !unread.includes(i.id),
  )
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

const hasPoint = (c: ConfigSpeeds) =>
  [...c.prefill, ...c.generation].some((p) => p !== null)

/** A row for each configuration with a point, or that writes text on a running
 * instance (of `instance` alone when given), by name then id (SP138.7). */
function rowsOf(
  configurations: ConfigSpeeds[],
  instances: Instance[],
  instance: string | undefined,
): ConfigSpeeds[] {
  const active = new Set(
    instances.filter((i) => i.state === 'active').map((i) => i.id),
  )
  return configurations
    .filter(
      (c) =>
        hasPoint(c) ||
        (c.use === 'text' &&
          c.current.some(
            (id) =>
              (instance === undefined || id === instance) && active.has(id),
          )),
    )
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
function Figure({
  points,
  quiet,
}: {
  points: Point[]
  /** Nobody records it: no figure says there was none (SP138.24). */
  quiet: boolean
}) {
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
  if (!last && quiet) return null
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
  quiet,
}: {
  label: string
  points: Point[]
  figures: boolean
  quiet: boolean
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
        <span>{figures && <Figure points={points} quiet={quiet} />}</span>{' '}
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
function SpeedsLink() {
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

/** "Updated at", absent with no time, and the Live updates switch. */
export function LiveRow({
  at,
  on,
  onToggle,
}: {
  /** The moment of the figures, as an ISO string. */
  at: string | null
  on: boolean
  onToggle: (on: boolean) => void
}) {
  const [before, after] = t('node-usage-updated').split('{0}')
  return (
    <div className="usage-updated">
      {at === null || Number.isNaN(Date.parse(at)) ? (
        <p aria-hidden="true" />
      ) : (
        <p>
          {before}
          <time dateTime={at}>
            {new Date(at).toLocaleTimeString(undefined, {
              timeStyle: 'medium',
            })}
          </time>
          {after}
        </p>
      )}
      <label className="check" data-copy="skip">
        {t('node-usage-live')}
        <input
          type="checkbox"
          role="switch"
          checked={on}
          onChange={(e) => onToggle(e.target.checked)}
        />
        <span aria-hidden="true">
          {on ? t('node-usage-live-on') : t('node-usage-live-off')}
        </span>
      </label>
    </div>
  )
}

/** The Speeds section: of every configuration, or of one instance's. */
export function SpeedsSection({
  read,
  instances,
  instance,
  children,
}: {
  read: SpeedsRead
  /** The app's list, which names the instances and says which run. */
  instances: Instance[]
  /** The instance of the page, which its title names. */
  instance?: string
  /** What stands between the head and the rows. */
  children?: ReactNode
}) {
  const titleId = useId()
  // The focused link, so that an answer that takes it away does not lose the
  // focus (LT136.8).
  const held = useRef<Element | null>(null)
  useEffect(() => {
    if (held.current === null || held.current.isConnected) return
    held.current = null
    focusHeading()
  })
  const { status, data } = read
  const rows = rowsOf(data.configurations, instances, instance)
  const nameOf = (id: string) => {
    const found = instances.find((i) => i.id === id)
    return found === undefined ? id : instanceName(found)
  }
  const note =
    status === 'unavailable'
      ? t('speeds-unavailable')
      : status === 'failed'
        ? t('speeds-live-failed')
        : status === 'good' && rows.length === 0
          ? t('speeds-live-none')
          : t('speeds-live-note')
  const notYet =
    status === 'good'
      ? notCounted(data, instances).filter(
          (i) => instance === undefined || i.id === instance,
        )
      : []
  return (
    <section
      className="gateway-speeds"
      onFocus={(e) => (held.current = e.target)}
      onBlur={() => (held.current = null)}
    >
      <div className="speeds-head">
        <h2 id={titleId}>{t('speeds-title')}</h2>
        {status !== 'unavailable' && <SpeedsLink />}
      </div>
      {children}
      {data.unread.map((id) => (
        <p key={id} className="notice">
          <Icon name="triangle-alert" />
          <span>{t('speeds-unread', nameOf(id))}</span>
        </p>
      ))}
      {/* One row's room until the first answer, so it moves nothing
          (SP138.19). */}
      {status === 'pending' && (
        <div className="speed metric" aria-hidden="true">
          <p className="speed-name mono">
            <Line />
          </p>
          <div className="speed-charts">
            <Tile
              label={t('speeds-prefill')}
              points={[]}
              figures={false}
              quiet
            />
            <Tile
              label={t('speeds-generation')}
              points={[]}
              figures={false}
              quiet
            />
          </div>
        </div>
      )}
      {rows.length > 0 && (
        <ul className="plain speed-list" role="list" aria-labelledby={titleId}>
          {rows.map((row) => {
            const names = row.instances.map(nameOf).join(', ')
            const quiet =
              row.current.length > 0 &&
              row.current.every((id) => data.unread.includes(id))
            return (
              <li key={row.config} className="speed metric">
                <p className="speed-name mono">
                  <WindowLink
                    href={`#/speeds/${row.config}`}
                    target={`private-ai-speeds-${row.config}`}
                    height={860}
                  >
                    <span>{row.name}</span>{' '}
                    <span className="visually-hidden">
                      {t('speeds-history-of', names)}
                    </span>
                  </WindowLink>
                </p>
                {instance === undefined && <p className="muted">{names}</p>}
                <div className="speed-charts">
                  <Tile
                    label={t('speeds-prefill')}
                    points={row.prefill}
                    figures={status === 'good'}
                    quiet={quiet}
                  />
                  <Tile
                    label={t('speeds-generation')}
                    points={row.generation}
                    figures={status === 'good'}
                    quiet={quiet}
                  />
                </div>
              </li>
            )
          })}
        </ul>
      )}
      <p className="muted" data-copy="skip">
        {note}
      </p>
      {notYet.map((i) => (
        <p key={i.id} className="muted">
          {t('speeds-not-yet', instanceName(i))}
        </p>
      ))}
    </section>
  )
}

/** How long after an answer an instance's page reads again, and how long with
 * no observer (SP138.19, .20). */
const POLL_MS = 5000
const UNAVAILABLE_MS = 30_000

/** An instance's own speeds, read by its page's section, with a switch of its
 * own (brief 138, PL3). */
export function InstanceSpeeds({
  id,
  instances,
}: {
  id: string
  instances: Instance[]
}) {
  const [read, setRead] = useState(NO_SPEEDS)
  const [live, setLive] = useState(true)
  // With no observer, not asked again before this.
  const soonest = useRef(0)
  // The read on its way, which Off then On waits for instead of a second one.
  const reading = useRef<Promise<SpeedsOutcome> | null>(null)

  useEffect(() => {
    if (!live) return
    let current = true
    let busy = false
    let timer: ReturnType<typeof setTimeout> | undefined
    const ask = async () => {
      clearTimeout(timer)
      if (!current || busy || document.visibilityState === 'hidden') return
      const wait = soonest.current - Date.now()
      if (wait > 0) {
        timer = setTimeout(() => void ask(), wait)
        return
      }
      busy = true
      reading.current ??= fetchSpeeds(id).finally(() => {
        reading.current = null
      })
      const got = await reading.current
      busy = false
      if (!current) return
      const pause = got.kind === 'unavailable' ? UNAVAILABLE_MS : POLL_MS
      if (got.kind === 'unavailable') soonest.current = Date.now() + pause
      setRead((now) => nextSpeeds(now, got))
      timer = setTimeout(() => void ask(), pause)
    }
    const onVisible = () => void ask()
    document.addEventListener('visibilitychange', onVisible)
    void ask()
    return () => {
      current = false
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [id, live])

  return (
    <SpeedsSection read={read} instances={instances} instance={id}>
      {read.status !== 'unavailable' && (
        <LiveRow
          at={read.at?.toISOString() ?? null}
          on={live}
          onToggle={setLive}
        />
      )}
    </SpeedsSection>
  )
}
