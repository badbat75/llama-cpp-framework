// The Models offered section of Settings > Gateway (fe/briefs/111-gateway-synopsis.md,
// slice GS111a): the paths the gateway offers, the models on each and the
// instances that serve them, one read of GET /api/gateway/routes made when the
// unit shown is active. The gateway's verdicts (`available`, `routed`,
// `startable`, `switching`) give each model its word and each instance its
// reason (brief 127, GW10.19 to GW10.22). Slice GS111b
// (fe/briefs/111b-gateway-synopsis-live.md) makes it live: a poll every 5 s
// with the Live updates Switch, the stale line, and a change of a model's
// availability said once.
import { useCallback, useEffect, useRef, useState } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import {
  instanceName,
  switchingIn,
  switchingText,
  type Instance,
  type InstancesStore,
  type Switching,
} from './Instances.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'

type RouteInstance = {
  id: string
  engine: string
  label: string | null
  port: number
  state: string
  health: string
  listed: boolean
  routed: boolean
  /** Null when the answer has none (an earlier gateway, GW10.22). */
  startable: boolean | null
  switching: Switching | null
}
type RouteModel = {
  name: string
  available: boolean
  instances: RouteInstance[]
}
type RoutePath = { path: string; endpoints: string[]; models: RouteModel[] }

/** The poll's cadence, counted from the previous answer (brief 59 GL.1). */
const POLL_MS = 5000

/** What the section shows: the first read open, answered with the paths, or
 * failed with the sentence that says why. */
type Read =
  | { kind: 'pending' }
  | { kind: 'paths'; paths: RoutePath[] }
  | { kind: 'failed'; text: string }

function instanceIn(v: unknown): RouteInstance | null {
  if (
    !isRecord(v) ||
    typeof v.id !== 'string' ||
    typeof v.engine !== 'string' ||
    !(v.label === null || typeof v.label === 'string') ||
    typeof v.port !== 'number' ||
    typeof v.state !== 'string' ||
    typeof v.health !== 'string' ||
    typeof v.listed !== 'boolean' ||
    typeof v.routed !== 'boolean'
  )
    return null
  return {
    id: v.id,
    engine: v.engine,
    label: v.label === '' ? null : v.label,
    port: v.port,
    state: v.state,
    health: v.health,
    listed: v.listed,
    routed: v.routed,
    startable: typeof v.startable === 'boolean' ? v.startable : null,
    switching: switchingIn(v.switching),
  }
}

function modelIn(v: unknown): RouteModel | null {
  if (
    !isRecord(v) ||
    typeof v.name !== 'string' ||
    typeof v.available !== 'boolean' ||
    !Array.isArray(v.instances)
  )
    return null
  const instances = v.instances.map(instanceIn)
  if (instances.some((i) => i === null)) return null
  return {
    name: v.name,
    available: v.available,
    instances: instances as RouteInstance[],
  }
}

function pathIn(v: unknown): RoutePath | null {
  if (
    !isRecord(v) ||
    typeof v.path !== 'string' ||
    !Array.isArray(v.endpoints) ||
    !v.endpoints.every((e) => typeof e === 'string') ||
    !Array.isArray(v.models)
  )
    return null
  const models = v.models.map(modelIn)
  if (models.some((m) => m === null)) return null
  return {
    path: v.path,
    endpoints: v.endpoints as string[],
    models: models as RouteModel[],
  }
}

/** The answer's paths, null for a body of another shape. */
function pathsIn(body: unknown): RoutePath[] | null {
  if (!isRecord(body) || !Array.isArray(body.paths)) return null
  const paths = body.paths.map(pathIn)
  return paths.some((p) => p === null) ? null : (paths as RoutePath[])
}

/** The reason a running instance is not routed to (GS111.7), null when there
 * is nothing to blame. */
function reasonOf(i: RouteInstance): string | null {
  if (i.routed || i.state !== 'active') return null
  if (i.health === 'unknown') return t('gateway-routes-checking')
  if (i.health === 'down') return t('gateway-routes-not-answering')
  if (i.health === 'up' && !i.listed) return t('gateway-routes-not-listed')
  return null
}

/** An answer whose instances all lack `startable` is read by `available` and
 * `routed` alone (GW10.22). */
const isOld = (paths: RoutePath[]) =>
  paths.every((p) =>
    p.models.every((m) => m.instances.every((i) => i.startable === null)),
  )

type Word = 'available' | 'on-request' | 'unavailable'

/** A model's word, the first that holds (GW10.19). */
function wordOf(model: RouteModel, old: boolean): Word {
  if (!model.available) return 'unavailable'
  if (old || model.instances.some((i) => i.routed)) return 'available'
  return model.instances.some((i) => i.startable || i.switching !== null)
    ? 'on-request'
    : 'unavailable'
}

/** A stopped instance of a model listed with none routed: whether a request is
 * blocked from starting it is the instance rows' to say. */
const mayBeBlocked = (i: RouteInstance, model: RouteModel) =>
  model.available &&
  !model.instances.some((one) => one.routed) &&
  (i.state === 'inactive' || i.state === 'failed')

/** For an instance marked and in a group, the first member up that no request
 * can stop, unmarked or serving no model, which keeps a request from starting
 * it (GW10.20); else undefined. */
function blockerOf(
  id: string,
  rows: Instance[],
  serving: Set<string>,
): Instance | undefined {
  const self = rows.find((row) => row.id === id)
  if (self?.startOnRequest !== true || self.group === null) return undefined
  return rows.find(
    (row) =>
      row.id !== id &&
      row.group === self.group &&
      (row.startOnRequest === false ||
        (row.startOnRequest === true && !serving.has(row.id))) &&
      (row.state === 'active' || row.state === 'activating'),
  )
}

/** The one reason of an instance line (GW10.20). */
function lineReason(
  i: RouteInstance,
  model: RouteModel,
  old: boolean,
  rows: Instance[] | null,
  serving: Set<string>,
): string | null {
  // Before the first good read of the list there are no names to say.
  const switching =
    rows === null ? null : switchingText(i.id, i.switching, rows)
  if (switching !== null) return switching
  if (i.startable) return t('gateway-routes-startable')
  const blocker =
    !old && rows !== null && mayBeBlocked(i, model)
      ? blockerOf(i.id, rows, serving)
      : undefined
  if (blocker !== undefined)
    return t('gateway-routes-blocked', instanceName(blocker))
  return reasonOf(i)
}

const byName = (a: RouteModel, b: RouteModel) =>
  a.name.localeCompare(b.name, undefined, {
    sensitivity: 'base',
    numeric: true,
  })

function InstanceLine({
  item,
  reason,
}: {
  item: RouteInstance
  reason: string | null
}) {
  return (
    <li>
      <a href={`#/instances/${encodeURIComponent(item.id)}`}>
        {instanceName(item)}
      </a>{' '}
      {item.label !== null && (
        <span className="muted">
          {item.engine === 'strata'
            ? t('engine-name-strata')
            : t('engine-name-llama.cpp')}
        </span>
      )}{' '}
      <span>
        <StateShape state={item.state} />
        {stateLabel(item.state)}
      </span>{' '}
      {reason !== null && (
        <span className="gateway-routes-reason">{reason}</span>
      )}
    </li>
  )
}

type LineFacts = {
  old: boolean
  rows: Instance[] | null
  /** The instances any path's model lists. */
  serving: Set<string>
}

function ModelItem({
  model,
  old,
  rows,
  serving,
}: { model: RouteModel } & LineFacts) {
  const word = wordOf(model, old)
  return (
    <li>
      <div className="gateway-routes-head">
        <span className="mono">{model.name}</span>
        <span className="gateway-routes-available" data-word={word}>
          <StateShape state={word === 'available' ? 'active' : 'inactive'} />
          {word === 'available'
            ? t('gateway-routes-available')
            : word === 'on-request'
              ? t('gateway-routes-on-request')
              : t('gateway-routes-unavailable')}
        </span>
      </div>
      <ul
        className="gateway-routes-instances"
        role="list"
        aria-label={t('gateway-routes-served-by')}
      >
        {model.instances.map((i) => (
          <InstanceLine
            key={i.id}
            item={i}
            reason={lineReason(i, model, old, rows, serving)}
          />
        ))}
      </ul>
    </li>
  )
}

function PathBlock({
  item,
  old,
  rows,
  serving,
}: { item: RoutePath } & LineFacts) {
  return (
    <>
      <h3 className="gateway-routes-path">
        <span className="mono">{item.path}</span>
      </h3>
      <p className="gateway-routes-endpoints">
        <span className="muted">{t('gateway-routes-endpoints')}</span>{' '}
        {item.endpoints.map((e, i) => (
          <span key={e}>
            {i > 0 && ', '}
            <code>
              {e.startsWith(`${item.path}/`) ? e.slice(item.path.length) : e}
            </code>
          </span>
        ))}
      </p>
      {item.models.length > 0 && (
        <ul className="gateway-routes" role="list">
          {[...item.models].sort(byName).map((m) => (
            <ModelItem
              key={m.name}
              model={m}
              old={old}
              rows={rows}
              serving={serving}
            />
          ))}
        </ul>
      )}
    </>
  )
}

/** Each model's availability by name, one answer's paths together: Available
 * and On request both count (GW10.21). */
function availability(paths: RoutePath[]): Map<string, boolean> {
  const old = isOld(paths)
  const out = new Map<string, boolean>()
  for (const p of paths)
    for (const m of p.models)
      out.set(
        m.name,
        (out.get(m.name) ?? false) || wordOf(m, old) !== 'unavailable',
      )
  return out
}

/** The availability changes of GS111.19: a model now available (turned or
 * new and available), or no longer (turned or gone while available). */
function changesOf(before: Map<string, boolean>, now: Map<string, boolean>) {
  const out: { name: string; available: boolean }[] = []
  for (const [name, available] of now)
    if (available && !before.get(name)) out.push({ name, available })
    else if (!available && before.get(name)) out.push({ name, available })
  for (const [name, available] of before)
    if (available && !now.has(name)) out.push({ name, available: false })
  return out
}

/** The pairs (model, instance) an answer lists. */
function linesOf(paths: RoutePath[]): Set<string> {
  const out = new Set<string>()
  for (const p of paths)
    for (const m of p.models)
      for (const i of m.instances) out.add(`${m.name}\u0000${i.id}`)
  return out
}

function Heading() {
  return (
    <>
      <h2 id="gateway-routes-title" tabIndex={-1}>
        {t('gateway-routes-title')}
      </h2>
      <p className="intro">{t('gateway-routes-intro')}</p>
    </>
  )
}

export default function GatewayRoutes({
  store,
  state,
  hold,
  onSignedOut,
  onNotInstalled,
}: {
  /** The app's instance list: the names a switch line says (GW10.17). */
  store: InstancesStore
  /** The state of the unit shown: the route is read only while it is active. */
  state: string
  /** The page's own action runs (the Switch write, the section's save, a
   * key's write): no read is sent until it ends. */
  hold: boolean
  onSignedOut: (reason: SignedOut) => void
  /** A 422 gateway-not-installed: the page's not-installed view. */
  onNotInstalled: () => void
}) {
  // Leaving active unmounts the live part: the list, the baseline of what is
  // said and the Updated time are forgotten (GS111.13a).
  if (state === 'active')
    return (
      <LiveRoutes
        store={store}
        hold={hold}
        onSignedOut={onSignedOut}
        onNotInstalled={onNotInstalled}
      />
    )
  return (
    <section id="gateway-routes" aria-labelledby="gateway-routes-title">
      <Heading />
      <p id="gateway-routes-message">
        {state === 'activating'
          ? t('gateway-routes-starting')
          : t('gateway-routes-off')}
      </p>
      <div id="gateway-routes-status" role="status" />
    </section>
  )
}

function LiveRoutes({
  store,
  hold,
  onSignedOut,
  onNotInstalled,
}: {
  store: InstancesStore
  hold: boolean
  onSignedOut: (reason: SignedOut) => void
  onNotInstalled: () => void
}) {
  const [read, setRead] = useState<Read>({ kind: 'pending' })
  const [updated, setUpdated] = useState<Date | null>(null)
  const [liveOn, setLiveOn] = useState(true)
  const [said, setSaid] = useState('')
  const { stale, good, failed, forget } = useStaleState()
  const [rows, setRows] = useState<Instance[] | null>(null)
  useEffect(
    () =>
      store.watch((a) => {
        if (Array.isArray(a)) setRows(a)
      }),
    [store],
  )
  // The callbacks change with every render of the page; the poll runs from
  // the Switch, the hold and the section's arrival, not from them.
  const callbacks = useRef({ onSignedOut, onNotInstalled })
  const can = useRef({ liveOn, hold })
  useEffect(() => {
    callbacks.current = { onSignedOut, onNotInstalled }
    can.current = { liveOn, hold }
  })
  const alive = useRef(true)
  const inFlight = useRef(false)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const stopped = useRef(false)
  const hasGood = useRef(false)
  const baseline = useRef<{
    avail: Map<string, boolean>
    lines: Set<string>
  } | null>(null)
  const saidRef = useRef('')
  const frame = useRef<number | null>(null)
  const moveFocus = useRef(false)
  const heading = useRef<HTMLHeadingElement>(null)
  const section = useRef<HTMLElement>(null)

  // The timer's tick: the read it runs is defined below the timer.
  const again = useRef<() => void>(() => undefined)
  const clearTimer = useCallback(() => {
    if (timer.current !== null) {
      clearTimeout(timer.current)
      timer.current = null
    }
  }, [])

  /** Say the sentence: a sentence equal to the one in the region is said
   * again by emptying it and setting the text in the next frame. */
  const say = useCallback((text: string) => {
    if (frame.current !== null) cancelAnimationFrame(frame.current)
    if (text === saidRef.current) {
      saidRef.current = ''
      setSaid('')
      frame.current = requestAnimationFrame(() => {
        frame.current = null
        saidRef.current = text
        setSaid(text)
      })
      return
    }
    saidRef.current = text
    setSaid(text)
  }, [])

  /** The focused instance link the answer removes: the focus goes to the h2
   * after the answer shows (GS111.17). */
  const focusLosing = (paths: RoutePath[]): boolean => {
    const link = document.activeElement
    if (!(link instanceof HTMLAnchorElement)) return false
    if (!section.current?.contains(link)) return false
    const line = link.closest('li')
    const name = line?.parentElement?.closest('li')?.querySelector('.mono')
    const id = decodeURIComponent(link.hash.split('/').pop() ?? '')
    if (!name) return false
    return !linesOf(paths).has(`${name.textContent}\u0000${id}`)
  }

  const readNow = useCallback(async (): Promise<void> => {
    if (inFlight.current || stopped.current) return
    inFlight.current = true
    clearTimer()
    let reply
    try {
      reply = await call('/api/gateway/routes')
    } catch {
      reply = null
    }
    inFlight.current = false
    if (!alive.current) return
    const next = () => {
      if (
        !alive.current ||
        stopped.current ||
        !can.current.liveOn ||
        can.current.hold
      )
        return
      clearTimer()
      timer.current = setTimeout(() => {
        timer.current = null
        if (
          can.current.liveOn &&
          !can.current.hold &&
          document.visibilityState === 'visible'
        )
          again.current()
      }, POLL_MS)
    }
    if (reply !== null) {
      if (sessionEnded(reply)) {
        stopped.current = true
        callbacks.current.onSignedOut('ended')
        return
      }
      if (sessionRevoked(reply)) {
        stopped.current = true
        callbacks.current.onSignedOut('revoked')
        return
      }
    }
    const key = reply === null ? '' : apiError(reply.body)?.key
    if (
      reply !== null &&
      reply.status === 422 &&
      key === 'gateway-not-installed'
    ) {
      stopped.current = true
      callbacks.current.onNotInstalled()
      return
    }
    const paths = reply !== null && reply.ok ? pathsIn(reply.body) : null
    if (paths !== null) {
      const avail = availability(paths)
      const before = baseline.current
      baseline.current = { avail, lines: linesOf(paths) }
      if (before !== null) {
        const changes = changesOf(before.avail, avail)
        if (changes.length === 1)
          say(
            changes[0]!.available
              ? t('gateway-routes-now-available', changes[0]!.name)
              : t('gateway-routes-now-unavailable', changes[0]!.name),
          )
        else if (changes.length > 1)
          say(t('gateway-routes-changed', String(changes.length)))
      }
      if (focusLosing(paths)) moveFocus.current = true
      hasGood.current = true
      good()
      setUpdated(new Date())
      setRead({ kind: 'paths', paths })
      // The list is read only while a line needs it: the names of a switch,
      // and whether a stopped instance is blocked.
      const needsRows = paths.some((p) =>
        p.models.some((m) =>
          m.instances.some(
            (i) => i.switching !== null || (!i.startable && mayBeBlocked(i, m)),
          ),
        ),
      )
      if (needsRows) void store.read()
    } else {
      if (hasGood.current) failed()
      setRead((prev) =>
        prev.kind === 'paths'
          ? prev
          : {
              kind: 'failed',
              text:
                reply !== null &&
                reply.status === 503 &&
                key === 'gateway-unreachable'
                  ? t('api-gateway-unreachable')
                  : t('gateway-routes-read-failed'),
            },
      )
    }
    next()
  }, [clearTimer, say, good, failed, store])

  useEffect(() => {
    again.current = () => void readNow()
  }, [readNow])

  // A read at once when the section arrives, the Switch turns On or the
  // page's action ends; the timer is dropped while Off or held (GS111.13,
  // GS111.14).
  useEffect(() => {
    if (!liveOn || hold) {
      clearTimer()
      return
    }
    if (document.visibilityState !== 'hidden') again.current()
  }, [liveOn, hold, readNow, clearTimer])

  // The tab returning reads at once (GS111.15).
  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState === 'hidden') {
        clearTimer()
        return
      }
      if (can.current.liveOn && !can.current.hold) void readNow()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [readNow, clearTimer])

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
      clearTimer()
      if (frame.current !== null) cancelAnimationFrame(frame.current)
    }
  }, [clearTimer])

  useEffect(() => {
    if (!moveFocus.current) return
    moveFocus.current = false
    heading.current?.focus()
  }, [read])

  let body
  if (read.kind === 'pending') {
    body = (
      <Loading
        text={t('gateway-routes-loading')}
        shape={
          <ul className="gateway-routes" role="list">
            <li>
              <Lines n={2} />
            </li>
            <li>
              <Lines n={2} />
            </li>
          </ul>
        }
      />
    )
  } else if (read.kind === 'failed') {
    body = <p id="gateway-routes-message">{read.text}</p>
  } else if (read.paths.length === 0) {
    body = <Empty whole />
  } else {
    const old = isOld(read.paths)
    const serving = new Set(
      read.paths.flatMap((p) =>
        p.models.flatMap((m) => m.instances.map((i) => i.id)),
      ),
    )
    body = read.paths.map((p) => (
      <div key={p.path}>
        <PathBlock item={p} old={old} rows={rows} serving={serving} />
        {p.models.length === 0 && <Empty />}
      </div>
    ))
  }

  // GW10.26: the way to Start on request, once an instance is listed.
  const listed =
    read.kind === 'paths' &&
    read.paths.some((p) => p.models.some((m) => m.instances.length > 0))

  const [before, after] = t('node-usage-updated').split('{0}')
  return (
    <section
      id="gateway-routes"
      aria-labelledby="gateway-routes-title"
      ref={section}
    >
      <h2 id="gateway-routes-title" tabIndex={-1} ref={heading}>
        {t('gateway-routes-title')}
      </h2>
      <p className="intro">{t('gateway-routes-intro')}</p>
      {listed && (
        <p className="muted" id="gateway-routes-on-request-hint">
          {t('gateway-routes-on-request-hint')}
        </p>
      )}
      <div className="gateway-routes-live">
        {updated !== null && (
          <p>
            {before}
            <time dateTime={updated.toISOString()}>
              {updated.toLocaleTimeString(undefined, { timeStyle: 'medium' })}
            </time>
            {after}
          </p>
        )}
        <label className="check" data-copy="skip">
          {t('node-usage-live')}
          <input
            id="gateway-routes-live"
            type="checkbox"
            role="switch"
            checked={liveOn}
            onChange={(e) => {
              if (e.target.checked) {
                baseline.current = null
                forget()
              }
              setLiveOn(e.target.checked)
            }}
          />
          <span aria-hidden="true">
            {liveOn ? t('node-usage-live-on') : t('node-usage-live-off')}
          </span>
        </label>
      </div>
      <StaleLine since={liveOn ? stale : null} />
      <div id="gateway-routes-status" role="status">
        {said}
      </div>
      {body}
    </section>
  )
}

function Empty({ whole = false }: { whole?: boolean }) {
  return (
    <p
      id={whole ? 'gateway-routes-message' : undefined}
      className="gateway-routes-empty"
    >
      {t('gateway-routes-empty')}{' '}
      <a href="#/profiles/instance">{t('gateway-routes-empty-link')}</a>
    </p>
  )
}
