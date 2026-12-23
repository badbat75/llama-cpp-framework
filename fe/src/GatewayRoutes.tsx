// The gateway's live traffic window (#/traffic, fe/briefs/134-traffic-window.md):
// the endpoints the gateway offers, the models on each and the instances that
// serve them, drawn as the tree of fe/briefs/132-gateway-live-traffic.md.
// The gateway's verdicts (`available`, `routed`, `startable`, `switching`)
// give each instance's row its word and its reason (brief 127, GW10.20 to
// GW10.22), and say which models are available. The window polls every 5 s
// with the Live updates Switch, says a change of a model's availability once,
// keeps the session while open with Live updates On, and keeps the tree on
// screen when the session ends.
import { useCallback, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import GatewaySpeeds, {
  NO_SPEEDS,
  SpeedsLink,
  speedsIn,
  type SpeedsRead,
} from './GatewaySpeeds.tsx'
import GatewayTree, { type Block, type Row } from './GatewayTree.tsx'
import { readList, writeList } from './CardControls.tsx'
import { NewTabLink } from './WindowLink.tsx'
import { Icon } from './Icon.tsx'
import {
  branchOf,
  liveOf,
  rowKey,
  useTraffic,
  type Frame,
  type Lost,
  type TrafficCallbacks,
} from './gatewayTraffic.ts'
import {
  instanceName,
  switchingIn,
  switchingText,
  type Instance,
  type InstancesStore,
  type Switching,
} from './Instances.tsx'
import PageHeading from './PageHeading.tsx'
import { focusHeading } from './ReadAgain.tsx'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import { StaleWords, useStaleState } from './StaleState.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'

type RouteInstance = {
  id: string
  /** The configuration it runs, null when the gateway does not say. */
  config: string | null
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
  /** The endpoints it answers; null when the gateway does not say. */
  endpoints: string[] | null
  service: string | null
}
type RouteModel = {
  name: string
  available: boolean
  instances: RouteInstance[]
}
type RoutePath = {
  path: string
  endpoints: string[]
  /** The endpoints the gateway answers itself. */
  answeredByGateway: string[]
  models: RouteModel[]
}

/** The poll's cadence, counted from the previous answer (brief 59 GL.1). */
const POLL_MS = 5000
/** An older gateway is asked for the speeds again no sooner (LT136.11). */
const SPEEDS_UNSUPPORTED_MS = 30_000
/** How often the open window reads the gateway's log, so the session lives
 * (LT134.17). */
const KEEP_ALIVE_MS = 5 * 60_000

/** What the window shows: the first read open, answered with the paths, a
 * gateway that is off or starting, or a failed read with the sentence that says
 * why. */
type Read =
  | { kind: 'pending' }
  | { kind: 'paths'; paths: RoutePath[] }
  | { kind: 'off' }
  | { kind: 'starting' }
  | { kind: 'failed'; text: string }

const isTexts = (v: unknown): v is string[] =>
  Array.isArray(v) && v.every((one) => typeof one === 'string')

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
    config: typeof v.config === 'string' ? v.config : null,
    engine: v.engine,
    label: v.label === '' ? null : v.label,
    port: v.port,
    state: v.state,
    health: v.health,
    listed: v.listed,
    routed: v.routed,
    startable: typeof v.startable === 'boolean' ? v.startable : null,
    switching: switchingIn(v.switching),
    endpoints: isTexts(v.endpoints) ? v.endpoints : null,
    service: typeof v.service === 'string' ? v.service : null,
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
    !isTexts(v.endpoints) ||
    !Array.isArray(v.models)
  )
    return null
  const models = v.models.map(modelIn)
  if (models.some((m) => m === null)) return null
  return {
    path: v.path,
    endpoints: v.endpoints,
    answeredByGateway: isTexts(v.answeredByGateway) ? v.answeredByGateway : [],
    models: models as RouteModel[],
  }
}

/** The answer's paths, null for a body of another shape. */
export function pathsIn(body: unknown): RoutePath[] | null {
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

/** Stopped, started by a request and in no switch: On request (LT132.7). */
const isOnRequest = (i: RouteInstance) =>
  i.state === 'inactive' && i.startable === true && i.switching === null

/** The one reason of a row (GW10.20). */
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
  // The word On request already says it (LT132.8).
  if (i.startable) return isOnRequest(i) ? null : t('gateway-routes-startable')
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

/** A row the stream showed: traffic of a model and instance on a path. */
type Seen = {
  path: string
  model: string
  engine: string
  id: string
}

/** The tree's blocks: one per endpoint of each path, in the answer's order,
 * then the rows whose paths are not known, once (LT132.3 to LT132.5). Traffic
 * on a path its model is not listed under adds the row at that path's end. */
function blocksOf(
  paths: RoutePath[],
  rows: Instance[] | null,
  seen: Seen[],
): Block[] {
  const old = isOld(paths)
  const serving = new Set(
    paths.flatMap((p) => p.models.flatMap((m) => m.instances.map((i) => i.id))),
  )
  const rowOf = (model: RouteModel, i: RouteInstance): Row => ({
    key: rowKey(model.name, i.engine, i.id),
    model: model.name,
    instance: i,
    onRequest: isOnRequest(i),
    reason: lineReason(i, model, old, rows, serving),
  })
  const rowsWhere = (p: RoutePath, holds: (i: RouteInstance) => boolean) =>
    [...p.models]
      .sort(byName)
      .flatMap((m) => m.instances.filter(holds).map((i) => rowOf(m, i)))
  const models = paths.flatMap((p) => p.models)
  /** The rows seen on an endpoint that are not listed there, of instances the
   * answer knows and whose paths it says. */
  const added = (e: string, listed: Row[]) =>
    seen
      .filter((s) => s.path === e)
      .flatMap((s) => {
        const key = rowKey(s.model, s.engine, s.id)
        const its = (i: RouteInstance) => i.engine === s.engine && i.id === s.id
        const model =
          models.find((m) => m.name === s.model && m.instances.some(its)) ??
          models.find((m) => m.instances.some(its))
        const instance = model?.instances.find(its)
        return !instance?.endpoints?.length || listed.some((r) => r.key === key)
          ? []
          : [rowOf({ ...model!, name: s.model }, instance)]
      })
  const blocks: Block[] = paths.flatMap((p) =>
    p.endpoints.map((e) => {
      const self = p.answeredByGateway.includes(e)
      const listed = rowsWhere(p, (i) => i.endpoints?.includes(e) === true)
      return {
        key: JSON.stringify([p.path, e]),
        path: e,
        endpoint: e.startsWith(`${p.path}/`) ? e.slice(p.path.length) : e,
        self,
        rows: self ? listed : [...listed, ...added(e, listed)],
      }
    }),
  )
  const unknown = new Map(
    paths
      .flatMap((p) => rowsWhere(p, (i) => !i.endpoints?.length))
      .map((row) => [row.key, row]),
  )
  if (unknown.size > 0)
    blocks.push({
      key: 'unknown',
      path: null,
      endpoint: null,
      self: false,
      rows: [...unknown.values()],
    })
  return blocks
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

const lostText = (lost: Lost) =>
  lost === 'full'
    ? t('api-gateway-traffic-full')
    : lost === 'unsupported'
      ? t('api-gateway-traffic-unsupported')
      : t('gateway-traffic-lost')

const reducedMotion = () =>
  window.matchMedia?.('(prefers-reduced-motion: reduce)')

/** The Animation switch (brief 132 LT132.27): Off under reduced motion, it
 * follows the system when that changes, and is not stored. */
function useMotion() {
  const [motion, setMotion] = useState(() => !reducedMotion()?.matches)
  useEffect(() => {
    const query = reducedMotion()
    const follow = (e: MediaQueryListEvent) => setMotion(!e.matches)
    query?.addEventListener('change', follow)
    return () => query?.removeEventListener('change', follow)
  }, [])
  return [motion, setMotion] as const
}

/** The gateway's unit, when the routes say it is unreachable: null when this
 * read says nothing either. */
async function readUnit() {
  try {
    const reply = await call('/api/gateway/enabled')
    const body = reply.ok && isRecord(reply.body) ? reply.body : null
    return {
      reply,
      installed: body?.installed !== false,
      state: typeof body?.state === 'string' ? body.state : null,
    }
  } catch {
    return null
  }
}

/** Where the folded branches are remembered (brief 135 LT135.16). */
const FOLDED_KEY = 'pai-cards:traffic'

const hasModels = (paths: RoutePath[]) => paths.some((p) => p.models.length > 0)

export default function GatewayRoutes({
  store,
  onSignedOut,
  onRenewed,
}: {
  /** The app's instance list: the names a switch line says (GW10.17). */
  store: InstancesStore
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the window's dialog (LT134.16). */
  onRenewed: (session: Session) => boolean
}) {
  const [read, setRead] = useState<Read>({ kind: 'pending' })
  const [updated, setUpdated] = useState<Date | null>(null)
  const [liveOn, setLiveOn] = useState(true)
  const [motion, setMotion] = useMotion()
  const [said, setSaid] = useState('')
  // The session ended under the tree on screen (LT134.15).
  const [ended, setEnded] = useState(false)
  const [notInstalled, setNotInstalled] = useState(false)
  const [speeds, setSpeeds] = useState<SpeedsRead>(NO_SPEEDS)
  const speedsInFlight = useRef(false)
  const speedsAfter = useRef(0)
  const signIn = useSignInDialog('session-sign-in')
  // Read once, before the tree is first drawn (LT135.17).
  const [folded, setFolded] = useState(() => readList(FOLDED_KEY) ?? [])
  // The rows the stream has shown, kept until the window is left.
  const [seen, setSeen] = useState<Seen[]>([])
  const see = useCallback((traffic: Frame['traffic']) => {
    setSeen((old) => {
      const known = new Set(old.map((s) => JSON.stringify(s)))
      const more = traffic.flatMap(({ path, model, engine, id }) => {
        if (model === null || engine === null || id === null) return []
        const one = { path, model, engine, id }
        const text = JSON.stringify(one)
        if (known.has(text)) return []
        known.add(text)
        return [one]
      })
      return more.length === 0 ? old : [...old, ...more]
    })
  }, [])
  const { stale, good, failed, forget } = useStaleState()
  const [rows, setRows] = useState<Instance[] | null>(null)
  useEffect(
    () =>
      store.watch((a) => {
        if (Array.isArray(a)) setRows(a)
      }),
    [store],
  )
  // The callbacks change with every render of the app; the poll runs from the
  // Switch and the window's arrival, not from them.
  const signedOut = useRef(onSignedOut)
  const can = useRef({ liveOn })
  useEffect(() => {
    signedOut.current = onSignedOut
    can.current = { liveOn }
  })
  const alive = useRef(true)
  const inFlight = useRef(false)
  // The number of the read on its way: the session's end drops it.
  const reads = useRef(0)
  const timer = useRef<ReturnType<typeof setTimeout> | null>(null)
  const stopped = useRef(false)
  const endedRef = useRef(false)
  const hasTree = useRef(false)
  const hasGood = useRef(false)
  const baseline = useRef<Map<string, boolean> | null>(null)
  const saidRef = useRef('')
  const frame = useRef<number | null>(null)
  const focused = useRef<Element | null>(null)

  // The timer's tick: the read it runs is defined below the timer.
  const again = useRef<() => void>(() => undefined)
  const clearTimer = useCallback(() => {
    if (timer.current !== null) {
      clearTimeout(timer.current)
      timer.current = null
    }
  }, [])

  /** A 401 or 403 to any read: with a tree on screen an ended session keeps
   * it (LT134.15), else the app signs out. */
  const sessionOver = useCallback(
    (reason: SignedOut) => {
      if (reason === 'ended' && hasTree.current) {
        if (endedRef.current) return
        endedRef.current = true
        reads.current++
        inFlight.current = false
        clearTimer()
        setEnded(true)
        return
      }
      stopped.current = true
      clearTimer()
      signedOut.current(reason)
    },
    [clearTimer],
  )

  /** Notes a focused row link or fold button, before an answer that may take
   * it away. */
  const holdFocus = useCallback(() => {
    const active = document.activeElement
    focused.current = active?.closest(
      'li.gateway-leaf, .gateway-path h2, #gateway-traffic-fold, #gateway-routes-message, li.speed, a[href="#/speeds"]',
    )
      ? active
      : null
  }, [])

  const uninstalled = useCallback(() => {
    holdFocus()
    stopped.current = true
    clearTimer()
    setNotInstalled(true)
  }, [clearTimer, holdFocus])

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

  /** The gateway serves nothing: the tree gives way, and what was remembered
   * to say changes is forgotten (LT134.11). */
  const stoppedServing = useCallback(
    (kind: 'off' | 'starting') => {
      holdFocus()
      hasTree.current = false
      hasGood.current = false
      baseline.current = null
      saidRef.current = ''
      setSaid('')
      setSeen([])
      forget()
      setUpdated(null)
      setRead({ kind })
    },
    [forget, holdFocus],
  )

  /** The speeds of the last 5 minutes, asked with each read of the routes,
   * which never wait for it (LT136.10). */
  const readSpeeds = useCallback(async () => {
    if (speedsInFlight.current || Date.now() < speedsAfter.current) return
    speedsInFlight.current = true
    let reply
    try {
      reply = await call('/api/gateway/speeds?range=5m&poll=1')
    } catch {
      reply = null
    }
    speedsInFlight.current = false
    if (!alive.current || stopped.current) return
    const key = reply === null ? '' : apiError(reply.body)?.key
    if (reply !== null) {
      if (sessionEnded(reply)) return sessionOver('ended')
      if (sessionRevoked(reply)) return sessionOver('revoked')
      if (reply.status === 422 && key === 'gateway-not-installed')
        return uninstalled()
    }
    const data = reply !== null && reply.ok ? speedsIn(reply.body) : null
    const unsupported =
      reply?.status === 422 && key === 'gateway-traffic-unsupported'
    if (unsupported) speedsAfter.current = Date.now() + SPEEDS_UNSUPPORTED_MS
    holdFocus()
    setSpeeds((now) =>
      data !== null
        ? { status: 'good', before: 'good', data }
        : unsupported
          ? { status: 'unsupported', before: 'unsupported', data: [] }
          : { ...now, status: 'failed' },
    )
  }, [sessionOver, uninstalled, holdFocus])

  const readNow = useCallback(async (): Promise<void> => {
    if (inFlight.current || stopped.current) return
    inFlight.current = true
    clearTimer()
    const n = ++reads.current
    const asked = call('/api/gateway/routes')
    void readSpeeds()
    let reply
    try {
      reply = await asked
    } catch {
      reply = null
    }
    if (!alive.current || n !== reads.current) return
    const next = () => {
      inFlight.current = false
      if (
        !alive.current ||
        stopped.current ||
        endedRef.current ||
        !can.current.liveOn
      )
        return
      clearTimer()
      timer.current = setTimeout(() => {
        timer.current = null
        if (can.current.liveOn && document.visibilityState === 'visible')
          again.current()
      }, POLL_MS)
    }
    const key = reply === null ? '' : apiError(reply.body)?.key
    if (reply !== null) {
      if (sessionEnded(reply)) {
        inFlight.current = false
        return sessionOver('ended')
      }
      if (sessionRevoked(reply)) return sessionOver('revoked')
    }
    const unreachable = reply?.status === 503 && key === 'gateway-unreachable'
    const gone = reply?.status === 422 && key === 'gateway-not-installed'
    // An ended session is over until an answer only a session gets.
    if (endedRef.current) {
      if (!reply?.ok && !unreachable && !gone) return next()
      endedRef.current = false
      setEnded(false)
    }
    if (gone) return uninstalled()
    const paths = reply !== null && reply.ok ? pathsIn(reply.body) : null
    if (paths !== null) {
      const avail = availability(paths)
      const before = baseline.current
      baseline.current = avail
      if (before !== null) {
        const changes = changesOf(before, avail)
        if (changes.length === 1)
          say(
            changes[0]!.available
              ? t('gateway-routes-now-available', changes[0]!.name)
              : t('gateway-routes-now-unavailable', changes[0]!.name),
          )
        else if (changes.length > 1)
          say(t('gateway-routes-changed', String(changes.length)))
      }
      holdFocus()
      hasTree.current = hasModels(paths)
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
      return next()
    }
    if (unreachable) {
      if (!can.current.liveOn) return next()
      const unit = await readUnit()
      if (!alive.current || n !== reads.current) return
      if (unit !== null) {
        if (sessionEnded(unit.reply)) {
          inFlight.current = false
          return sessionOver('ended')
        }
        if (sessionRevoked(unit.reply)) return sessionOver('revoked')
        if (!unit.installed) return uninstalled()
        if (unit.state !== null && unit.state !== 'active') {
          stoppedServing(unit.state === 'activating' ? 'starting' : 'off')
          return next()
        }
      }
    }
    if (hasGood.current) failed()
    holdFocus()
    setRead((prev) =>
      prev.kind === 'paths'
        ? prev
        : {
            kind: 'failed',
            text: unreachable
              ? t('api-gateway-unreachable')
              : t('gateway-routes-read-failed'),
          },
    )
    next()
  }, [
    clearTimer,
    say,
    good,
    failed,
    store,
    sessionOver,
    uninstalled,
    stoppedServing,
    holdFocus,
    readSpeeds,
  ])

  useEffect(() => {
    again.current = () => void readNow()
  }, [readNow])

  // A read at once when the window arrives or the Switch turns On; the timer
  // is dropped while Off.
  useEffect(() => {
    if (!liveOn) {
      clearTimer()
      return
    }
    if (document.visibilityState !== 'hidden') again.current()
  }, [liveOn, readNow, clearTimer])

  // The window seen again reads at once (GS111.15); so does its focus while
  // the session is ended (LT134.16).
  useEffect(() => {
    const onVisible = () => {
      if (document.visibilityState === 'hidden') {
        clearTimer()
        return
      }
      if (can.current.liveOn) void readNow()
    }
    const onFocus = () => {
      if (endedRef.current && can.current.liveOn) void readNow()
    }
    document.addEventListener('visibilitychange', onVisible)
    window.addEventListener('focus', onFocus)
    return () => {
      document.removeEventListener('visibilitychange', onVisible)
      window.removeEventListener('focus', onFocus)
    }
  }, [readNow, clearTimer])

  // The open window keeps the session (LT134.17), hidden too: a read of the
  // gateway's log, its lines dropped.
  const renewing = useRef(false)
  useEffect(() => {
    if (!liveOn || ended || notInstalled) return
    let current = true
    const renew = () => {
      if (renewing.current) return
      renewing.current = true
      call('/api/logs/gateway')
        .then((reply) => {
          if (!current) return
          if (sessionEnded(reply)) sessionOver('ended')
          else if (sessionRevoked(reply)) sessionOver('revoked')
        })
        .catch(() => undefined)
        .finally(() => {
          renewing.current = false
        })
    }
    renew()
    const every = setInterval(renew, KEEP_ALIVE_MS)
    return () => {
      current = false
      clearInterval(every)
    }
  }, [liveOn, ended, notInstalled, sessionOver])

  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
      clearTimer()
      if (frame.current !== null) cancelAnimationFrame(frame.current)
    }
  }, [clearTimer])

  // The focus goes to the h1 on arrival, only while nothing else holds it.
  useEffect(() => {
    const active = document.activeElement
    if (active === null || active === document.body) focusHeading()
  }, [])

  // The focused link's row or button left with the answer: the focus goes to the h1
  // (GS111.17, LT132.11).
  useEffect(() => {
    const link = focused.current
    focused.current = null
    if (link !== null && !link.isConnected) focusHeading()
  }, [read, notInstalled, speeds])

  // The stream is open only over a tree with a model (LT132.13).
  const callbacks = useRef<TrafficCallbacks>({
    onSignedOut: sessionOver,
    onNotInstalled: uninstalled,
  })
  const traffic = useTraffic(
    liveOn &&
      !ended &&
      !notInstalled &&
      read.kind === 'paths' &&
      hasModels(read.paths),
    callbacks,
    see,
  )

  /** The sign-in of the window's dialog (LT134.16). */
  function signedInAgain(session: Session): void {
    flushSync(() => {
      onRenewed(session)
      endedRef.current = false
      setEnded(false)
    })
    signIn.close()
    focusHeading()
    void readNow()
  }

  function keepFolded(next: string[]) {
    setFolded(next)
    writeList(FOLDED_KEY, next)
  }

  const title = t('gateway-routes-title')
  if (notInstalled)
    return (
      <>
        <div className="logs-bar traffic-bar">
          <PageHeading text={title} title={title} />
        </div>
        <p className="logs-message">{t('gateway-traffic-not-installed')}</p>
        <p>
          <a href="#/">{t('not-found-home')}</a>
        </p>
      </>
    )

  const blocks =
    read.kind === 'paths' && hasModels(read.paths)
      ? blocksOf(read.paths, rows, seen)
      : []
  const branches = blocks.map(branchOf).filter((b) => b !== null)
  const allFolded = branches.every((b) => folded.includes(b))

  let body
  // GW10.26: the way to Start on request, once an instance is listed.
  let listed = false
  if (read.kind === 'pending') {
    body = (
      <Loading
        text={t('gateway-routes-loading')}
        shape={
          <ul className="plain" role="list">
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
  } else if (read.kind !== 'paths') {
    body = (
      <p id="gateway-routes-message">
        {read.kind === 'failed'
          ? read.text
          : read.kind === 'starting'
            ? t('gateway-routes-starting')
            : t('gateway-routes-off')}
        {read.kind === 'off' && (
          <>
            {' '}
            <NewTabLink href="#/settings/gateway">
              {t('gateway-traffic-open-settings')}
            </NewTabLink>
          </>
        )}
      </p>
    )
  } else if (!hasModels(read.paths)) {
    body = <Empty />
  } else {
    listed = read.paths.some((p) =>
      p.models.some((m) => m.instances.length > 0),
    )
    body = (
      <GatewayTree
        path={read.paths[0]!.path}
        blocks={blocks}
        live={liveOf(blocks, traffic)}
        motion={motion}
        folded={folded}
        onFold={(branch) =>
          keepFolded(
            folded.includes(branch)
              ? folded.filter((b) => b !== branch)
              : [...folded, branch],
          )
        }
        // An older gateway says no endpoints, or has no stream (LT132.22).
        legend={
          traffic.lost !== 'unsupported' &&
          read.paths.some((p) =>
            p.models.some((m) => m.instances.some((i) => i.endpoints !== null)),
          )
        }
      />
    )
  }

  const [before, after] = t('node-usage-updated').split('{0}')
  // The strip says one sentence, the first that applies (LT134.8).
  const strip = ended ? (
    t('gateway-traffic-session-ended')
  ) : liveOn && stale !== null ? (
    <StaleWords since={stale} />
  ) : traffic.frame === null && traffic.lost !== null ? (
    lostText(traffic.lost)
  ) : null
  return (
    <>
      <div className="logs-bar traffic-bar">
        <PageHeading text={title} title={title} />
        {branches.length > 0 && (
          <button
            type="button"
            id="gateway-traffic-fold"
            className="secondary"
            data-turn={allFolded ? undefined : ''}
            onClick={(e) => {
              e.currentTarget.focus()
              if (allFolded) keepFolded([])
              else
                keepFolded([
                  ...folded,
                  ...branches.filter((b) => !folded.includes(b)),
                ])
              say(
                allFolded
                  ? t('gateway-traffic-all-open')
                  : t('gateway-traffic-all-folded'),
              )
            }}
          >
            <Icon name="chevron-down" />
            {allFolded ? t('cards-expand-all') : t('cards-collapse-all')}
          </button>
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
                  // The figures wait for the answer asked now.
                  setSpeeds((now) =>
                    now.status === 'good' ? { ...now, status: 'pending' } : now,
                  )
                }
                setLiveOn(e.target.checked)
              }}
            />
            <span aria-hidden="true">
              {liveOn ? t('node-usage-live-on') : t('node-usage-live-off')}
            </span>
          </label>
          <label className="check" data-copy="skip">
            {t('gateway-traffic-animation')}
            <input
              id="gateway-traffic-animation"
              type="checkbox"
              role="switch"
              checked={motion}
              onChange={(e) => setMotion(e.target.checked)}
            />
            <span aria-hidden="true">
              {motion ? t('node-usage-live-on') : t('node-usage-live-off')}
            </span>
          </label>
        </div>
      </div>
      <div className="logs-strip">
        <span id="gateway-traffic-note" role="status">
          {strip !== null && (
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
      <div id="gateway-routes-status" className="visually-hidden" role="status">
        {said}
      </div>
      <div
        id="gateway-routes"
        className="traffic-box"
        role="region"
        aria-labelledby="page-heading"
        tabIndex={0}
      >
        <div className="traffic-content">
          {read.kind === 'paths' && hasModels(read.paths) && (
            <GatewaySpeeds
              paths={read.paths}
              read={speeds}
              live={liveOn && !ended}
              held={strip !== null}
            />
          )}
          {body}
          {/* With no tree the history link stands alone (LT136.9). */}
          {read.kind !== 'pending' &&
            !(read.kind === 'paths' && hasModels(read.paths)) && (
              <p>
                <SpeedsLink />
              </p>
            )}
          {listed && (
            <p className="muted" id="gateway-routes-on-request-hint">
              {t('gateway-routes-on-request-hint')}
            </p>
          )}
        </div>
      </div>
      {signIn.asking && (
        <SignInDialog
          onSignedIn={signedInAgain}
          // A read may have ended the wait meanwhile, and its button.
          onClose={() =>
            signIn.close(endedRef.current ? undefined : 'page-heading')
          }
        />
      )}
    </>
  )
}

function Empty() {
  return (
    <p id="gateway-routes-message" className="gateway-routes-empty">
      {t('gateway-routes-empty')}{' '}
      <NewTabLink href="#/profiles/instance">
        {t('gateway-routes-empty-link')}
      </NewTabLink>
    </p>
  )
}
