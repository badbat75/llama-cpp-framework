// The Models offered section of Settings > Gateway (fe/briefs/111-gateway-synopsis.md,
// slice GS111a): the paths the gateway offers, the models on each and the
// instances that serve them, one read of GET /api/gateway/routes made when the
// unit shown is active. The page derives nothing: the gateway's verdicts
// (`available`, `routed`) are shown as the answer gives them.
import { useEffect, useRef, useState } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { instanceName } from './Instances.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import { StateShape, stateLabel } from './StateBadge.tsx'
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
}
type RouteModel = {
  name: string
  available: boolean
  instances: RouteInstance[]
}
type RoutePath = { path: string; endpoints: string[]; models: RouteModel[] }

/** What the first read is: open, answered with the paths, or failed with the
 * sentence that says why. */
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

const byName = (a: RouteModel, b: RouteModel) =>
  a.name.localeCompare(b.name, undefined, {
    sensitivity: 'base',
    numeric: true,
  })

function InstanceLine({ item }: { item: RouteInstance }) {
  const reason = reasonOf(item)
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

function ModelItem({ model }: { model: RouteModel }) {
  return (
    <li>
      <div className="gateway-routes-head">
        <span className="mono">{model.name}</span>
        <span className="gateway-routes-available">
          <StateShape state={model.available ? 'active' : 'inactive'} />
          {model.available
            ? t('gateway-routes-available')
            : t('gateway-routes-unavailable')}
        </span>
      </div>
      <p className="gateway-routes-by muted">{t('gateway-routes-served-by')}</p>
      <ul role="list">
        {model.instances.map((i) => (
          <InstanceLine key={i.id} item={i} />
        ))}
      </ul>
    </li>
  )
}

function PathBlock({ item }: { item: RoutePath }) {
  return (
    <>
      <h3>
        <span className="mono">{item.path}</span>
      </h3>
      <p className="gateway-routes-endpoints">
        <span className="muted">{t('gateway-routes-endpoints')}</span>{' '}
        {item.endpoints.map((e, i) => (
          <span key={e}>
            {i > 0 && ', '}
            <code>{e}</code>
          </span>
        ))}
      </p>
      {item.models.length > 0 && (
        <ul className="gateway-routes" role="list">
          {[...item.models].sort(byName).map((m) => (
            <ModelItem key={m.name} model={m} />
          ))}
        </ul>
      )}
    </>
  )
}

export default function GatewayRoutes({
  state,
  onSignedOut,
  onNotInstalled,
}: {
  /** The state of the unit shown: the route is read only while it is active. */
  state: string
  onSignedOut: (reason: SignedOut) => void
  /** A 422 gateway-not-installed: the page's not-installed view. */
  onNotInstalled: () => void
}) {
  const [read, setRead] = useState<Read>({ kind: 'pending' })
  const active = state === 'active'
  // The callbacks change with every render of the page; the read runs from
  // the unit's becoming active, not from them.
  const callbacks = useRef({ onSignedOut, onNotInstalled })
  useEffect(() => {
    callbacks.current = { onSignedOut, onNotInstalled }
  })

  useEffect(() => {
    if (!active) return
    let current = true
    void (async () => {
      let reply
      try {
        reply = await call('/api/gateway/routes')
      } catch {
        if (current)
          setRead({ kind: 'failed', text: t('gateway-routes-read-failed') })
        return
      }
      if (!current) return
      if (sessionEnded(reply)) {
        callbacks.current.onSignedOut('ended')
        return
      }
      if (sessionRevoked(reply)) {
        callbacks.current.onSignedOut('revoked')
        return
      }
      const key = apiError(reply.body)?.key
      if (reply.status === 422 && key === 'gateway-not-installed') {
        callbacks.current.onNotInstalled()
        return
      }
      const paths = reply.ok ? pathsIn(reply.body) : null
      if (paths !== null) {
        setRead({ kind: 'paths', paths })
        return
      }
      setRead({
        kind: 'failed',
        text:
          reply.status === 503 && key === 'gateway-unreachable'
            ? t('api-gateway-unreachable')
            : t('gateway-routes-read-failed'),
      })
    })()
    return () => {
      current = false
    }
  }, [active])

  let body
  if (!active) {
    body = (
      <p id="gateway-routes-message">
        {state === 'activating'
          ? t('gateway-routes-starting')
          : t('gateway-routes-off')}
      </p>
    )
  } else if (read.kind === 'pending') {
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
    body = <Empty />
  } else {
    body = read.paths.map((p) => (
      <div key={p.path}>
        <PathBlock item={p} />
        {p.models.length === 0 && <Empty />}
      </div>
    ))
  }

  return (
    <section id="gateway-routes" aria-labelledby="gateway-routes-title">
      <h2 id="gateway-routes-title">{t('gateway-routes-title')}</h2>
      <p className="intro">{t('gateway-routes-intro')}</p>
      {body}
    </section>
  )
}

function Empty() {
  return (
    <p id="gateway-routes-message">
      {t('gateway-routes-empty')}{' '}
      <a href="#/profiles/instance">{t('nav-instance-profiles')}</a>
    </p>
  )
}
