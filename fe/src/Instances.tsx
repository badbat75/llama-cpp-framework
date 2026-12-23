// The manager's instances and the state of each, read from the bff's
// /api/instances. The list ends with the + of 17c, which opens the create form
// in place of a new instance (fe/briefs/16-server-profiles-and-instances.md,
// 17c.1a and 17c.2, as the 17c check of 2026-11-25 amends them).
import {
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import { Chip, ChipList } from './Chip.tsx'
import Dialog from './Dialog.tsx'
import { FieldError, Hint } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { refusalOf, type RefusalTable } from './refusal.ts'
import { reasonOf, type Reason } from './unfit.ts'
import { instanceHref } from './route.ts'
import {
  engineLabel,
  engineName,
  LLAMA,
  STRATA,
  useEngines,
} from './engines.ts'
import SignIn from './SignIn.tsx'
import type { Session, SignedOut } from './session.ts'
import {
  ACTIONS,
  actionDeadline,
  failureText,
  inactiveIn,
  runIcon,
  runLabel,
  runningText,
  sendAction,
  settledText,
  ACTION_MS,
  type Action,
} from './run.ts'
import { addressOfRow } from './instanceAddress.ts'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Loading, Lines } from './Skeleton.tsx'
import { StateShape, stateLabel } from './StateBadge.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import { t } from './strings.ts'
import { TrafficLink } from './WindowLink.tsx'
import {
  FailureText,
  failureIn,
  sameFailure,
  type Failure,
  type RunGate,
} from './InstanceFailure.tsx'
import { revealForm } from './revealForm.ts'

/** The wait of the Overview's poll between an answer and the next read
 * (fe/briefs/131-web-ui-leftovers.md, UL131.8). */
const POLL_MS = 5000

/**
 * An instance (fe/briefs/12-instance-tags.md): the id, the engine and the
 * state, plus the port of its server profile (0 when it has none), the two
 * lists of tags, the union and the instance's own, whether its service
 * starts at boot (fe/briefs/13-node-about.md, 13 N.1), and the name of its
 * server profile (fe/briefs/20-nodes-menu.md, 20 N.2).
 */
export type Instance = {
  id: string
  engine: string
  state: string
  port: number
  tags: string[]
  instanceTags: string[]
  /** The list's answer for that one instance, null when it has none. */
  boot: boolean | null
  /** The name of the server profile its record carries, null when it names
   * none (fe/briefs/20-nodes-menu.md, 20 N.2): the nav's link shows it, the
   * Overview's tile does not. */
  serverProfile: string | null
  /** The instance profile its record runs (brief 26, 26.13), null when the
   * record names none. */
  instanceProfile: string | null
  /** The host its record listens on (26.14), null when it sets none. */
  hostname: string | null
  /** The row's canonical bind (fe/briefs/66-bind-choice.md, BI.11): `all`, a
   * canonical list such as `localhost, eno1`, or `""` for an earlier address
   * the manager did not convert (then `hostname` says it). */
  bind: string
  /** Whether the manager draws the port (brief 66, BI.1). */
  dynamicPort: boolean
  /** The urls the row's bind answers on (brief 66 P2), empty when the row
   * names none. */
  urls: string[]
  /** The free label the user gave the instance (fe/briefs/16-server-profiles-and-instances.md,
   * 16 17f.1), null when it has none: `instanceName` is what every place shows. */
  label: string | null
  /** Whether the record can be removed (16 17c.6a): the page offers Remove
   * only when the list says `true`, so an answer that leaves the key out, or
   * spells it badly, offers nothing. */
  removable: boolean
  /** Whether the settings the list answers for it have not applied (30 N1.2),
   * the list's `converged` being `false`. */
  unfit: boolean
  /** The reason the settings did not apply, null when the list names none. */
  reason: Reason | null
  /** The reason the instance failed (brief 67, BLs4's flat pair), null unless
   * the row is failed and the list gives a reason the page knows: the
   * engine's line or a keyed result. */
  failure: Failure | null
  /** The word of the instances it takes turns with (brief 127), null when it
   * has none or it was not read. */
  group: string | null
  /** Whether requests start and stop it (brief 127), null when not read. */
  startOnRequest: boolean | null
  /** The switch it takes part in (brief 127), null when there is none. */
  switching: Switching | null
}

/** A switch a request asked for: `target` starts once `stopping` have
 * stopped (brief 127, section 3). */
export type Switching = { phase: string; target: string; stopping: string[] }

/** `switching` as an answer gives it, null for any other shape (GW10.22). */
export function switchingIn(value: unknown): Switching | null {
  if (!isRecord(value)) return null
  const { phase, target, stopping } = value
  return typeof phase === 'string' &&
    typeof target === 'string' &&
    Array.isArray(stopping) &&
    stopping.every((one) => typeof one === 'string')
    ? { phase, target, stopping: stopping as string[] }
    : null
}

/** The line instance `id` shows during a switch (GW10.17), null for none; the
 * names are those of `rows`, in their order. */
export function switchingText(
  id: string,
  switching: Switching | null,
  rows: Instance[],
): string | null {
  if (switching === null) return null
  const { phase, target, stopping } = switching
  const nameOf = (other: string) => {
    const row = rows.find((one) => one.id === other)
    return row === undefined ? t('name-unread') : instanceName(row)
  }
  if (id === target) {
    if (phase === 'starting') return t('switching-starting')
    if (phase !== 'waiting' && phase !== 'stopping') return null
    const rank = (one: string) => rows.findIndex((row) => row.id === one)
    const names = [...stopping].sort((a, b) => rank(a) - rank(b)).map(nameOf)
    return t('switching-waits', names.join(', '))
  }
  // Only the target's row and the rows of `stopping` carry the object.
  if (phase === 'waiting') return t('switching-when-idle', nameOf(target))
  if (phase === 'stopping') return t('switching-stops', nameOf(target))
  return null
}

/**
 * The name of an instance (16 17f.1): its label as the bff gives it when it is
 * a non-empty string, else `instance-name-auto` with the engine and the port
 * when the port is above 0, else `instance-unnamed` (28 V2c.1). Every place
 * that shows an instance uses this, and none shows the id.
 */
export function instanceName(
  item: Pick<Instance, 'label' | 'port' | 'engine'>,
): string {
  return item.label !== null
    ? item.label
    : item.port > 0
      ? t('instance-name-auto', item.engine, String(item.port))
      : t('instance-unnamed')
}

/** What the bff answered: the instances, or the key of the message saying why
 * not, `session-required` for a read that answered 401 (09 S1b.1). */
export type Answer = Instance[] | { error: string }

/** The message of an error key the bff answers; anything else is a failure. */
export function errorText(key: string): string {
  switch (key) {
    case 'client-unavailable':
      return t('instances-manager-unavailable')
    case 'client-not-authorized':
      return t('instances-not-authorized')
    default:
      return t('instances-failed')
  }
}

/** This instance in a successful answer, undefined when the answer is a failure
 * or the list has no such instance (the page's `instance-gone`). */
export function findInstance(answer: Answer, id: string): Instance | undefined {
  return Array.isArray(answer) ? answer.find((i) => i.id === id) : undefined
}

/** One item of the list reply, before its port and tags are read out. */
type Item = Record<string, unknown> & {
  id: string
  engine: string
  state: string
}

function isItem(value: unknown): value is Item {
  if (typeof value !== 'object' || value === null) return false
  const { id, engine, state } = value as Record<string, unknown>
  return (
    typeof id === 'string' &&
    id !== '' &&
    typeof engine === 'string' &&
    typeof state === 'string'
  )
}

/** `key` of an item as a list of tags: the list, `[]` when it is not one: the
 * tags are extra facts, so a strange item loses them and not the list. */
function tagsIn(item: Item, key: 'tags' | 'instanceTags'): string[] {
  const tags = item[key]
  return Array.isArray(tags) && tags.every((tag) => typeof tag === 'string')
    ? (tags as string[])
    : []
}

/** `port` of an item: a whole number of the range, 0 for anything else (the
 * bff answers 0 when the server profile has no port). */
function portIn(item: Item): number {
  const { port } = item
  return typeof port === 'number' &&
    Number.isInteger(port) &&
    port > 0 &&
    port <= 65535
    ? port
    : 0
}

/** `boot` of an item: the boolean, null for anything else, as a list that
 * carries no answer for that instance (fe/briefs/13-node-about.md, 13 N.1). */
function bootIn(item: Item): boolean | null {
  return typeof item.boot === 'boolean' ? item.boot : null
}

/** `serverProfile` of an item: the name as the manager spells it, null when
 * the item names none (fe/briefs/20-nodes-menu.md, 20 N.2): missing, null,
 * empty or not a string is no profile. */
function serverProfileIn(item: Item): string | null {
  const { serverProfile } = item
  return typeof serverProfile === 'string' && serverProfile !== ''
    ? serverProfile
    : null
}

/** `instanceProfile` of an item: the name as the manager spells it, null when
 * the item names none (26.13). */
function instanceProfileIn(item: Item): string | null {
  const { instanceProfile } = item
  return typeof instanceProfile === 'string' && instanceProfile !== ''
    ? instanceProfile
    : null
}

/** `hostname` of an item: the text, null when the record sets none (26.14). */
function hostnameIn(item: Item): string | null {
  const { hostname } = item
  return typeof hostname === 'string' && hostname !== '' ? hostname : null
}

/** `bind` of an item: the canonical text, `""` when the row carries none or one
 * of another shape (brief 66, BI.11). */
function bindIn(item: Item): string {
  return typeof item.bind === 'string' ? item.bind : ''
}

/** `urls` of an item: the list of strings, `[]` when the row carries none or
 * one of another shape (brief 66 P2). */
function urlsIn(item: Item): string[] {
  return Array.isArray(item.urls)
    ? item.urls.filter((one): one is string => typeof one === 'string')
    : []
}

/** `label` of an item: the label as the manager gives it, null when the
 * instance has none (16 17f.1): missing, null, the empty string or not a
 * string is no label. A label of spaces is a label, kept as it is. */
function labelIn(item: Item): string | null {
  return typeof item.label === 'string' && item.label !== '' ? item.label : null
}

/** `removable` of an item: true only when the item says so (16 17c.6a). */
function removableIn(item: Item): boolean {
  return item.removable === true
}

/** `group` of an item: a non-empty string, else null (brief 127). */
function groupIn(item: Item): string | null {
  return typeof item.group === 'string' && item.group !== '' ? item.group : null
}

/** `startOnRequest` of an item: the boolean, else null (GW10.6). */
function startOnRequestIn(item: Item): boolean | null {
  return typeof item.startOnRequest === 'boolean' ? item.startOnRequest : null
}

/** The instance an item of the reply describes. */
function instanceOf(item: Item): Instance {
  return {
    id: item.id,
    engine: item.engine,
    state: item.state,
    port: portIn(item),
    tags: tagsIn(item, 'tags'),
    instanceTags: tagsIn(item, 'instanceTags'),
    boot: bootIn(item),
    serverProfile: serverProfileIn(item),
    instanceProfile: instanceProfileIn(item),
    hostname: hostnameIn(item),
    bind: bindIn(item),
    dynamicPort: item.dynamicPort === true,
    urls: urlsIn(item),
    label: labelIn(item),
    removable: removableIn(item),
    unfit: item.converged === false,
    reason: reasonOf(item.reason),
    // 67 SF.1: the reason only a failed row can hold, and only as one of the
    // five keys with args an array of strings.
    failure: item.state === 'failed' ? failureIn(item.failure) : null,
    group: groupIn(item),
    startOnRequest: startOnRequestIn(item),
    switching: switchingIn(item.switching),
  }
}

/** The tags the manager refused, with the values for its text and the status
 * that answered it (a 422 with a key the fe does not know is shown with the
 * key, any other status is a request that did not go through). */
export type TagsRefusal = { key: string; args: string[]; status: number }

/** Writes an instance's own tags (the tags route of
 * fe/briefs/12-instance-tags.md): 'saved' on 2xx, 'signed-out' on 401,
 * 'revoked' on a 403 `session-not-administrator`, a refusal as its key and
 * args, else the answer's key or 'failed'. */
export async function writeTags(
  id: string,
  tags: string[],
): Promise<'saved' | 'signed-out' | 'revoked' | TagsRefusal | string> {
  try {
    const reply = await call(`/api/instances/${encodeURIComponent(id)}/tags`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ tags }),
    })
    if (reply.ok) return 'saved'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const refusal = apiError(reply.body)
    return refusal === null ? 'failed' : { ...refusal, status: reply.status }
  } catch {
    return 'failed'
  }
}

/** Writes an instance's label (`PUT /api/instances/<id>/label`, 16 17f.6):
 * 'saved' on 204, 'signed-out' on 401, 'revoked' on a 403
 * `session-not-administrator`, a refusal as its key and args, else the answer's
 * key or 'failed'. The body is the text trimmed, `""` for the clear. */
export async function writeLabel(
  id: string,
  label: string,
): Promise<'saved' | 'signed-out' | 'revoked' | TagsRefusal | string> {
  try {
    const reply = await call(`/api/instances/${encodeURIComponent(id)}/label`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ label }),
    })
    if (reply.ok) return 'saved'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const refusal = apiError(reply.body)
    return refusal === null ? 'failed' : { ...refusal, status: reply.status }
  } catch {
    return 'failed'
  }
}

/** Reads the node's server profiles (`GET /api/profiles/server`, the route of
 * fe/briefs/api-contract.md, the profiles the new-tag pill suggests from,
 * 15 C2): its body on 2xx, null for anything else, the session's ending
 * included. The suggestion is a help, so a read that failed says nothing. */
export async function readServerProfiles(): Promise<unknown> {
  return readListQuietly('/api/profiles/server')
}

/** Reads the node's model profiles the same silent way (`GET /api/profiles/model`,
 * 31 B.4): their body on 2xx, null otherwise, so a failed read brings no tag. */
export function readModelProfilesQuietly(): Promise<unknown> {
  return readListQuietly('/api/profiles/model')
}

async function readListQuietly(path: string): Promise<unknown> {
  try {
    const reply = await call(path)
    return reply.ok ? reply.body : null
  } catch {
    return null
  }
}

/** The tags of the box: split on commas and white space, empty pieces dropped,
 * order, case and repeats kept as typed (12 T1.6): the manager is the judge of
 * the rule, and its refusal says what to fix. */
export function tagsFrom(text: string): string[] {
  return text.split(/[\s,]+/).filter((tag) => tag !== '')
}

/** Two lists of tags, the same when one is a re-typing of the other, so
 * `v2,gpu` is `v2, gpu` (12 T1.13). */
export function sameTags(a: string[], b: string[]): boolean {
  return a.length === b.length && a.every((tag, i) => tag === b[i])
}

/** The instances from the reply, or the error key; never the reply's text. */
async function readInstances(): Promise<Answer> {
  try {
    const reply = await call('/api/instances')
    if (sessionEnded(reply)) return { error: 'session-required' }
    if (!reply.ok) {
      const key = apiError(reply.body)?.key
      const known =
        key === 'client-unavailable' || key === 'client-not-authorized'
      return { error: known ? key : 'failed' }
    }
    if (!Array.isArray(reply.body) || !reply.body.every(isItem))
      return { error: 'failed' }
    return reply.body.map(instanceOf)
  } catch {
    return { error: 'failed' }
  }
}

/**
 * The app's one read of /api/instances (fe/briefs/01-server.md, 41): at most
 * one request in flight, a read asked meanwhile gets its answer, and every
 * answer reaches the watchers (the nav).
 */
export type InstancesStore = {
  read: () => Promise<Answer>
  /**
   * A read whose request is sent from now on: it waits for the one in
   * flight, if any, then reads (an action is settled only by such a read),
   * unless `wanted` says false by then (its answer is then the waited one's).
   */
  fresh: (wanted?: () => boolean) => Promise<Answer>
  /** Calls `listener` with every answer from now on; returns the unwatch. */
  watch: (listener: (answer: Answer) => void) => () => void
  /** The port a create answered for `id` (26.15): the list that follows it may
   * carry none for the new record, so every answer shows this one until the
   * list gives a port of its own. */
  remember: (id: string, port: number) => void
}

export function instancesStore(): InstancesStore {
  let inFlight: Promise<Answer> | null = null
  const listeners = new Set<(answer: Answer) => void>()
  const created = new Map<string, number>()
  const read = () => {
    inFlight ??= readInstances().then((answer) => {
      const a = Array.isArray(answer)
        ? answer.map((i) =>
            i.port === 0 && created.has(i.id)
              ? { ...i, port: created.get(i.id)! }
              : i,
          )
        : answer
      inFlight = null
      for (const listener of listeners) listener(a)
      return a
    })
    return inFlight
  }
  return {
    read,
    fresh(wanted = () => true) {
      if (inFlight === null) return read()
      return inFlight.then((a) => (wanted() ? read() : a))
    },
    watch(listener) {
      listeners.add(listener)
      return () => {
        listeners.delete(listener)
      }
    },
    remember(id, port) {
      created.set(id, port)
    },
  }
}

/**
 * The name of every instance of the app's list, by id (16 17f.4): a page that
 * names an instance it did not read, like a server profile's "Used by", says it
 * by the word the menu uses. `instance-unnamed` for an instance the list does
 * not have (before the read, or one the manager removed).
 */
export type NameOf = (id: string, unknown?: string) => string

export function useInstanceNames(store: InstancesStore): NameOf {
  const [names, setNames] = useState<Record<string, string>>({})
  useEffect(() => {
    // The list is polled, so the names are compared: an answer that changes
    // none of them asks for no re-render.
    let last = ''
    const unwatch = store.watch((answer) => {
      if (!Array.isArray(answer)) return
      const map = Object.fromEntries(answer.map((i) => [i.id, instanceName(i)]))
      const key = JSON.stringify(map)
      if (key === last) return
      last = key
      setNames(map)
    })
    return unwatch
  }, [store])
  return useMemo(() => {
    return (id: string, unknown = t('instance-unnamed')) => names[id] ?? unknown
  }, [names])
}

/**
 * An instance as a link to its page, named as the menu names it (16 17f.4): the
 * name alone, so what a reader hears as the link is the name (2.4.4). The id is
 * the route, never text (28 V2c.1).
 */
export function InstanceLink({
  id,
  nameOf,
}: {
  /** The instance's id: the key, and the route. */
  id: string
  /** The names of the app's list. */
  nameOf: NameOf
}) {
  return <a href={instanceHref(id)}>{nameOf(id)}</a>
}

export default function Instances({
  store,
  host,
  gatewayShown,
  onSignedOut,
  onRenewed,
}: {
  store: InstancesStore
  /** The host the shell read (fe/briefs/13-node-about.md, 13 N.5): it names
   * the section; null before the read answers and after a failure, when the
   * words of today stand. */
  host: string | null
  /** The menu's read of the gateway: the heading then has the traffic link
   * beside it (138 SP138.1, SP138.2). */
  gatewayShown: boolean
  /** Raised when the read answers 401, the session being gone (09 S1b.1). */
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the create form's dialog (16 17c.5, as 17b.5): true when the
   * form stays. */
  onRenewed: (session: Session) => boolean
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)

  useEffect(() => {
    let live = true
    store.read().then((a) => {
      if (!live) return
      if (!Array.isArray(a) && a.error === 'session-required') {
        onSignedOut('ended')
        return
      }
      setAnswer(a)
    })
    return () => {
      live = false
    }
  }, [store, onSignedOut])

  // Every answer reaches the watcher, whoever asked for it, so every tile
  // redraws with a tile's write's fresh read (23 A1.2). A later read that
  // fails leaves the tiles: the Overview's own message is the first read's
  // (S1b.2), and the stale-state line says the rest (UL131.11).
  const { stale, good, failed } = useStaleState()
  useEffect(
    () =>
      store.watch((a) => {
        if (!Array.isArray(a)) {
          failed()
          return
        }
        good()
        setAnswer(a)
      }),
    [store, good, failed],
  )

  // The poll (UL131.8, UL131.9): once the list is on screen, the next read
  // goes a wait after the last answer heard, shorter while a switch is listed
  // (GW10.16); no timer while the page is hidden, one read on the return.
  const listed = Array.isArray(answer)
  const wait =
    Array.isArray(answer) && answer.some((i) => i.switching !== null)
      ? ACTION_MS
      : POLL_MS
  const formOpenRef = useRef(false)
  useEffect(() => {
    if (!listed) return
    let timer: ReturnType<typeof setTimeout> | undefined
    const arm = () => {
      clearTimeout(timer)
      if (document.visibilityState !== 'hidden')
        timer = setTimeout(() => void store.read(), wait)
    }
    const unwatch = store.watch((a) => {
      // UL131.12: a session gone signs out, unless the New instance form holds
      // something to lose.
      if (
        !Array.isArray(a) &&
        a.error === 'session-required' &&
        !formOpenRef.current
      )
        onSignedOut('ended')
      else arm()
    })
    const shown = () => {
      if (document.visibilityState === 'hidden') clearTimeout(timer)
      else void store.read()
    }
    document.addEventListener('visibilitychange', shown)
    arm()
    return () => {
      unwatch()
      clearTimeout(timer)
      document.removeEventListener('visibilitychange', shown)
    }
  }, [store, listed, wait, onSignedOut])

  /** Read again, after a failed read (23 A9.2): the answer on screen, then the
   * focus on the h1. */
  const readAgain = async () => {
    const a = await store.fresh()
    if (!Array.isArray(a) && a.error === 'session-required')
      onSignedOut('ended')
    else {
      flushSync(() => setAnswer(a))
      focusHeading()
    }
  }

  return (
    <section>
      <div className="instances-head">
        <h2>{host ?? t('instances-title')}</h2>
        {gatewayShown && <TrafficLink />}
      </div>
      {listed && <StaleLine since={stale} />}
      <Body
        answer={answer}
        formOpenRef={formOpenRef}
        store={store}
        onRenewed={onRenewed}
        onReadAgain={readAgain}
      />
    </section>
  )
}

/** The engine is shown only when it tells the instances apart. */
function manyEngines(instances: Instance[]): boolean {
  return new Set(instances.map((i) => i.engine)).size > 1
}

/** The instances as a list of tiles, or the message in their place, and the +
 * that ends the list (16 17c.1a). */
function Body({
  answer,
  store,
  onRenewed,
  onReadAgain,
  formOpenRef,
}: {
  answer: Answer | undefined
  /** Set while the New instance form is open (UL131.12). */
  formOpenRef: { current: boolean }
  /** The app's list, so a tile's write settles on its fresh read (23 A1.2). */
  store: InstancesStore
  onReadAgain: () => Promise<void>
  /** A sign-in in the create form's dialog (16 17c.5). */
  onRenewed: (session: Session) => boolean
}) {
  if (answer === undefined) {
    // The tiles' skeleton (17a.3): the shape of the list to come, two tiles of
    // three lines, so the section is no longer empty while the read runs.
    return (
      <Loading
        text={t('instances-loading')}
        shape={
          // The `.tiles` grid of the answer (17a.3, the U17a review): the two
          // skeleton tiles sit in the same grid, so the answer is not a jump in
          // width and count.
          <div className="tiles">
            <div className="tile">
              <Lines n={3} />
            </div>
            <div className="tile">
              <Lines n={3} />
            </div>
          </div>
        }
      />
    )
  }
  if (!Array.isArray(answer)) {
    return (
      <>
        <p>{errorText(answer.error)}</p>
        <ReadAgain onRead={onReadAgain} />
      </>
    )
  }
  const engines = manyEngines(answer)
  return (
    <>
      {/* role="list": WebKit drops the list semantics of a ul whose list-style is
          none, on purpose, and advises the explicit role (the follow-up of H6,
          08-hearth-h6-overview.md section 4). The count of instances is the fact. */}
      {answer.length === 0 ? (
        <p>{t('instances-empty')}</p>
      ) : (
        <ul className="tiles" role="list">
          {answer.map((i) => (
            <Tile
              key={i.id}
              instance={i}
              rows={answer}
              engines={engines}
              store={store}
            />
          ))}
        </ul>
      )}
      {/* The list's + (16 17c.1a): never while the list loads or after it
          failed, both returning above. */}
      <Create store={store} formOpenRef={formOpenRef} onRenewed={onRenewed} />
    </>
  )
}

/**
 * One line of a write's answer: its words, the link to the instance page when
 * the answer sends the user there (23 A1.4, 24 A1.2 D2), and the reason a
 * failed run's answer carries for a screen reader (67 SF.5).
 */
type WriteLine = { text: string; link: boolean; reason?: Failure }

/**
 * One line of a write's answer, in the row under the verbs (23 A1.2): its
 * words, and the link to the instance page when the answer asks the user to
 * go there, as the 17c refusal and the accepted write that has not settled
 * do (23 A1.4, 24 A1.2 D2).
 */
function WriteAnswer({
  role,
  className,
  id,
  line,
}: {
  /** `status` for the line that is always there, `alert` for a failure. */
  role: 'status' | 'alert'
  /** The line's class, when the sheet styles it. */
  className?: string
  /** The instance the link leads to. */
  id: string
  /** The line to show, null for an empty one. */
  line: WriteLine | null
}) {
  return (
    <p role={role} className={className}>
      {line?.text ?? ''}
      {/* The reason of a failed run, for a screen reader (67 SF.5): the eye
          reads it once on the tile, under the head row; the alert carries it
          so the outcome and the reason are heard together. */}
      {line?.reason !== undefined && (
        <>
          {' '}
          <span className="visually-hidden">
            <FailureText failure={line.reason} />
          </span>
        </>
      )}
      {line?.link && (
        <>
          {' '}
          <a href={instanceHref(id)}>{t('run-open-page')}</a>
        </>
      )}
    </p>
  )
}

/**
 * One tile: the id, the state, the engine when it tells the instances apart,
 * and the facts: the port, the tags and the boot state. Every fact comes with
 * the list, so its row is there with the tile (12 T1.2, and 13 N.1 for boot:
 * the Overview sends no boot read of its own). A fact with nothing to say has
 * no row, and a tile with no fact at all has no `dl`. The tags are the fixed
 * chips of brief 17 U17b, in the order of `tags`, the instance's own and the
 * profile's alike: the tile does not tell them apart, as it did not before.
 * The tile ends with the instance page's run verbs (23 A1.1), and the verbs
 * carry the write's answer in their own row (23 A1.2). A Start answers at
 * once (brief 67), so the tile follows its own run with reads of the shared
 * list, as the instance page does (67 SF.8), and shows a failed instance's
 * reason under its head row (67 SF.3).
 */
function Tile({
  instance,
  rows,
  engines,
  store,
}: {
  instance: Instance
  /** The list, for the names of the turns and of a switch (brief 127). */
  rows: Instance[]
  /** The engine line is there: the engines tell the instances apart. */
  engines: boolean
  /** The app's list: the tile follows its own run on fresh reads of it
   * (67 SF.8), and its answers redraw every tile through the watcher. */
  store: InstancesStore
}) {
  const { id, engine, state, port, tags, boot, unfit } = instance
  const name = instanceName(instance)
  const switchLine = switchingText(id, instance.switching, rows)
  const turns =
    instance.group === null
      ? []
      : rows.filter((row) => row.id !== id && row.group === instance.group)
  const marked = instance.startOnRequest === true
  // This tile's write (23 A1.2): one at a time, its answer under the verbs.
  const [busy, setBusy] = useState<Action | null>(null)
  const [status, setStatus] = useState<WriteLine | null>(null)
  const [alert, setAlert] = useState<WriteLine | null>(null)
  // 67 SF.7, as on the page: the reason the row held at the click, so the
  // reads that still answer with it are the old state, not the new run's. The
  // state only serves the render (hiding the reason line); the follow loop
  // carries its own copy as a closure variable, the two changed together.
  const [gate, setGate] = useState<RunGate>(null)
  // The follow of the tile's own run (67 SF.8), held outside React's render
  // cycle: the loop schedules its own next read from the answer's
  // continuation, so a second of the follow is one read even inside one
  // timer step (67 SF.9), and the unmount ends it.
  const follow = useRef<{ stop: () => void } | null>(null)
  // Whether the tile is still mounted (67 SF.9b): a write's answer that lands
  // after the unmount starts no follow and sets no state. Re-armed on every
  // mount, StrictMode's double effect included.
  const mounted = useRef(true)

  // The Overview's leaving ends the follow (67 SF.9): the loop's timers and
  // its live flag go with the unmount, and no read is sent after it; the flag
  // goes false with them, so a late answer sets nothing (67 SF.9b).
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
      follow.current?.stop()
    }
  }, [])

  // 67 SF.7: the reason line is hidden while the gate holds the reason the
  // row shows, so the old reason never reads as the new run's; it shows again
  // with the read that settled the run (the gate is then cleared).
  const gated = gate !== null && sameFailure(instance.failure, gate.failure)

  /** Follows the tile's own run (67 SF.8), called at the 2xx: the first fresh
   * read goes out at it, then one read per second while the answers say the
   * instance is moving, on the instance page's waits and deadlines (run.ts).
   * The loop ends at an outcome, at the deadline, or at the unmount. */
  function followRun(action: Action, gateNow: RunGate) {
    const deadline = actionDeadline(action)
    // 67 SF.7, as on the page: the reason the row held at the click is the
    // old state's until a read says another state or another reason. A read
    // still answering failed with it settles nothing and shows no reason; any
    // other read ends the gate, and the outcome below reads the reason the
    // row holds now.
    let gate: RunGate = gateNow
    let live = true
    let timer: ReturnType<typeof setTimeout> | undefined
    const stop = () => {
      live = false
      clearTimeout(timer)
      clearTimeout(ending)
      follow.current = null
    }
    const ending = setTimeout(
      () => {
        if (!live) return
        // The deadline ends the follow (67 SF.9): the line says the write went
        // and links the page that follows the state (24 A1.2 D2), and the
        // reason the row holds is the list's answer again (67 SF.7).
        stop()
        setBusy(null)
        setGate(null)
        setStatus({ text: t('run-requested'), link: true })
      },
      Math.max(0, deadline - Date.now()),
    )
    follow.current = { stop }
    const read = () => {
      store
        .fresh(() => live)
        .then((a) => {
          if (!live) return
          const found = findInstance(a, id)
          if (found !== undefined && gate !== null) {
            if (
              found.state === 'failed' &&
              sameFailure(found.failure, gate.failure)
            ) {
              timer = setTimeout(read, ACTION_MS)
              return
            }
            gate = null
            setGate(null)
          }
          if (found === undefined) {
            // The list no longer names the instance: the follow ends with the
            // line emptied, as the one fresh read of 23 A1.2 left it.
            stop()
            setBusy(null)
            setGate(null)
            setStatus(null)
            return
          }
          if (found.state === 'failed') {
            // 67 SF.5 and SF.8, in the tile: the failed run answers in the
            // alert, its reason riding in it for a screen reader, the status
            // line empties, and the line under the head row shows the reason
            // the settling read gave. The outcome words say what the action
            // was (67 SC.5), as on the page. The reads end with it.
            stop()
            setBusy(null)
            setGate(null)
            setStatus(null)
            setAlert(
              found.failure === null
                ? { text: t('run-ended-failed'), link: false }
                : {
                    text:
                      action === 'stop'
                        ? t('run-stop-failed')
                        : t('run-failed'),
                    link: false,
                    reason: found.failure,
                  },
            )
            return
          }
          const settled = settledText(action, found.state)
          if (settled !== null) {
            stop()
            setBusy(null)
            setGate(null)
            setStatus({ text: settled, link: false })
            return
          }
          timer = setTimeout(read, ACTION_MS)
        })
    }
    read()
  }

  async function run(action: Action) {
    if (busy !== null || inactiveIn(state, action)) return
    setBusy(action)
    setAlert(null)
    setStatus({ text: runningText(action), link: false })
    // 67 SF.7, as on the page: the reason the row holds at the click is the
    // old state's until the run's outcome, hidden from the click on.
    const gateNow: RunGate =
      instance.failure !== null ? { failure: instance.failure } : null
    setGate(gateNow)
    const result = await sendAction(id, action)
    // 67 SF.9b: the tile unmounted while the POST was pending: a dead tile's
    // answer starts no follow and sets no state.
    if (!mounted.current) return
    if (result === 'ok') {
      // 67 SF.8: the tile follows its own run. This is the action poll of the
      // instance page (fe/DESIGN.md 6 Live state): each read redraws every
      // tile through the store's watcher and holds the Overview's poll off.
      followRun(action, gateNow)
      return
    }
    setBusy(null)
    // The write never went: the row's reason is the old state's no longer a
    // question, and the line shows what the list says (67 SF.7).
    setGate(null)
    setStatus(null)
    setAlert({
      text: failureText(name, result),
      // The 17c start refusal is fixed on the instance page (23 A1.4).
      link: result === 'instance-no-model-profiles',
    })
    // A 504 is not confirmed: the state shown must follow the manager, so the
    // list is read now (16 17f.10): the watcher redraws every tile.
    if (result === 'client-timeout') void store.fresh()
  }

  return (
    <li className="tile">
      <div className="tile-head">
        <a className="tile-id" href={instanceHref(id)}>
          {name}
        </a>
        <span className="badge">
          <StateShape state={state} />
          {stateLabel(state)}
        </span>
      </div>
      {/* The reason a failed instance gives (brief 67 SF.3): right under the
          head row, hidden while the gate holds the reason the row shows, so
          the old reason never reads as the new run's. */}
      {instance.failure !== null && !gated && (
        <p className="tile-failure">
          <FailureText failure={instance.failure} plain />
        </p>
      )}
      {switchLine !== null && <p className="switching">{switchLine}</p>}
      {engines && (
        <p className="tile-engine">
          {engine === STRATA && <Icon name="mountain" />}
          {t('instance-engine', engineName(engine))}
        </p>
      )}
      {unfit && (
        <p className="notice">
          <Icon name="triangle-alert" />
          {t('unfit-tile')}
        </p>
      )}
      {(port > 0 ||
        tags.length > 0 ||
        boot !== null ||
        marked ||
        turns.length > 0) && (
        <dl className="tile-facts">
          {port > 0 && (
            <div>
              <dt>{t('instance-address-title')}</dt>
              <dd>
                {(() => {
                  // 23 A4.3: the same link as the page's, with no copy button.
                  const address = addressOfRow(instance)
                  if (address === null) return null
                  if ('url' in address)
                    return (
                      <a
                        href={address.url}
                        target="_blank"
                        rel="noopener noreferrer"
                      >
                        {address.url.replace(/\/$/, '')}
                      </a>
                    )
                  return 'none' in address
                    ? t('instance-address-none')
                    : t('instance-address-local')
                })()}
              </dd>
            </div>
          )}
          {tags.length > 0 && (
            <div>
              <dt>{t('instance-tags')}</dt>
              <dd>
                <ChipList>
                  {tags.map((tag) => (
                    <Chip key={tag} tag={tag} />
                  ))}
                </ChipList>
              </dd>
            </div>
          )}
          {boot !== null && (
            <div>
              <dt>{t('boot-label')}</dt>
              <dd>{boot ? t('instances-boot-on') : t('instances-boot-off')}</dd>
            </div>
          )}
          {marked && (
            <div>
              <dt>{t('on-request-start-label')}</dt>
              <dd>{t('instances-boot-on')}</dd>
            </div>
          )}
          {turns.length > 0 && (
            <div>
              <dt>{t('on-request-turns-label')}</dt>
              <dd>{turns.map(instanceName).join(', ')}</dd>
            </div>
          )}
        </dl>
      )}
      <RunButtons
        state={state}
        busy={busy}
        nameOf={name}
        onRun={(action) => void run(action)}
      >
        <WriteAnswer role="status" id={id} line={status} />
        {alert !== null && (
          <WriteAnswer
            role="alert"
            className="run-alert"
            id={id}
            line={alert}
          />
        )}
      </RunButtons>
    </li>
  )
}

/**
 * The three run verbs of one instance, in the order every page shows them
 * (23 A1.1): the instance page's header and the Overview's tile alike, with
 * the words, icons and state rules of `run.ts`. A state leaves its verbs
 * inactive, and a write in flight leaves all three so (23 A1.2): every one is
 * `aria-disabled`, never `disabled`, so the reader reaches it and hears why.
 * `children` are the write's answer, in the row under the verbs.
 */
export function RunButtons({
  state,
  busy,
  onRun,
  ids,
  nameOf,
  children,
}: {
  /** The instance's state, as the list gives it. */
  state: string
  /** The verb whose write is in flight, null while none is. */
  busy: Action | null
  /** Asks for one verb. */
  onRun: (action: Action) => void
  /** The id of each verb, as the instance page gives them for the focus a
   * sign-in in its dialog returns (45e); a tile has none. */
  ids?: (action: Action) => string
  /** The instance the accessible name carries after the visible word
   * (23 A1.3, "Start default"); a page with one instance needs none. */
  nameOf?: string
  /** The write's answer, under the verbs. */
  children?: ReactNode
}) {
  return (
    <div className="run-actions">
      {ACTIONS.map((action) => (
        <button
          key={action}
          {...(ids === undefined ? {} : { id: ids(action) })}
          type="button"
          className="secondary"
          aria-disabled={
            busy !== null || inactiveIn(state, action) ? true : undefined
          }
          onClick={() => onRun(action)}
        >
          <Icon name={runIcon(action)} />
          {runLabel(action)}
          {nameOf !== undefined && (
            <>
              {' '}
              <span className="visually-hidden">{` ${nameOf}`}</span>
            </>
          )}
        </button>
      ))}
      {children}
    </div>
  )
}

/** One row of the pool, as the create form reads it: the id, the port (null
 * when the reply's is no number) and the instance that runs it (null when
 * none does). */
export type PoolRow = {
  id: string
  port: number | null
  instance: string | null
  /** The engine the profile runs on (98.B3; llama.cpp when the reply names none). */
  engine: string
}

/** The pool the form's select lists: the rows, or the words of a read that
 * failed, with the Sign in when the read says the session is gone (16 17c.2:
 * a 401 is answered in the form, not by a sign-out). */
export type Pool = { rows: PoolRow[] } | { failed: string; signIn: boolean }

/** The rows of a pool reply: an item that names no id names nothing to pick,
 * so it is left out, as on the pool's own page (16 17a.4). */
export function poolRows(body: unknown): PoolRow[] {
  if (!Array.isArray(body)) return []
  const rows: PoolRow[] = []
  for (const item of body) {
    if (typeof item !== 'object' || item === null) continue
    const { id, port, instance, engine } = item as Record<string, unknown>
    if (typeof id !== 'string' || id === '') continue
    rows.push({
      id,
      port: typeof port === 'number' ? port : null,
      instance:
        typeof instance === 'string' && instance !== '' ? instance : null,
      engine: typeof engine === 'string' ? engine : LLAMA,
    })
  }
  return rows
}

/** `GET /api/profiles/server` for the create form (16 17c.2) and for the
 * instance page's switch (16 17d.6a). */
export async function readPool(): Promise<Pool> {
  try {
    const reply = await call('/api/profiles/server')
    if (reply.status === 401)
      return { failed: t('session-ended-retry'), signIn: true }
    if (sessionRevoked(reply))
      return { failed: t('session-revoked'), signIn: false }
    if (!reply.ok || !Array.isArray(reply.body))
      return {
        failed:
          apiError(reply.body)?.key === 'client-unavailable'
            ? t('api-client-unavailable')
            : t('server-profiles-failed'),
        signIn: false,
      }
    return { rows: poolRows(reply.body) }
  } catch {
    return { failed: t('server-profiles-failed'), signIn: false }
  }
}

/** The instance profiles the create form's select lists and the instance
 * page's switch offers (26.13, 26.15): their ids, in the pool's order, or the
 * words of a read that failed with the Sign in when it says the session is
 * gone. */
export type ProfileIds =
  | {
      ids: string[]
      names: Record<string, string>
      /** Each profile's engine, the engine of its server profile (98.B3). */
      engines: Record<string, string>
    }
  | {
      failed: string
      signIn: boolean
      /** A Read again can help: not for a session that ended or was revoked
       * (brief 119, NR119.1). */
      retry: boolean
    }

/** `GET /api/profiles/instance` as a list of ids. */
export async function readInstanceProfileIds(): Promise<ProfileIds> {
  try {
    const reply = await call('/api/profiles/instance')
    if (reply.status === 401)
      return { failed: t('session-ended-retry'), signIn: true, retry: false }
    if (sessionRevoked(reply))
      return { failed: t('session-revoked'), signIn: false, retry: false }
    const body = reply.body
    if (
      !reply.ok ||
      typeof body !== 'object' ||
      body === null ||
      !Array.isArray((body as { rows?: unknown }).rows)
    )
      return {
        failed:
          apiError(reply.body)?.key === 'client-unavailable'
            ? t('api-client-unavailable')
            : t('instance-profiles-failed'),
        signIn: false,
        retry: true,
      }
    const ids: string[] = []
    const names: Record<string, string> = {}
    const engines: Record<string, string> = {}
    for (const row of (body as { rows: unknown[] }).rows) {
      const fields = typeof row === 'object' && row !== null ? row : {}
      const { id, name, engine } = fields as {
        id?: unknown
        name?: unknown
        engine?: unknown
      }
      if (typeof id === 'string' && id !== '') ids.push(id)
      // A row with no string name is not offered: a null name could not be read
      // (28 V2b.3), and no row is offered by its id.
      if (typeof id === 'string' && typeof name === 'string') names[id] = name
      if (typeof id === 'string')
        engines[id] = typeof engine === 'string' ? engine : LLAMA
    }
    return { ids, names, engines }
  } catch {
    return { failed: t('instance-profiles-failed'), signIn: false, retry: true }
  }
}

/** The create refusals of 16 17c.5 and 28 V2c.3, the brief's table: the keys
 * whose text goes under Name, and the words of the rest. */
const CREATE_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'instance-bad-label':
        return t('api-instance-bad-label', ...args)
      case 'instance-label-taken':
        return t('api-instance-label-taken', ...args)
      case 'unknown-engine':
        return t('api-unknown-engine', ...args)
      case 'no-instance-profile-named':
        return t('api-no-instance-profile-named', ...args)
      case 'engine-ports-invalid':
        return t('api-engine-ports-invalid', ...args)
      case 'no-free-port':
        return t('api-no-free-port', ...args)
      case 'client-service-failed':
        // The service manager answered an error (17c.5, as `run.ts` reads it).
        return t('api-client-service-failed')
      default:
        return undefined
    }
  },
  field: (key) =>
    key === 'instance-bad-label' || key === 'instance-label-taken'
      ? 'label'
      : undefined,
}

/** The create form's opener: the list's + after the tiles, drawn and named as
 * 17b2.2 (16 17c.1a). The form it opens is its own, so closing it clears
 * everything the reader typed. */
function Create({
  store,
  formOpenRef,
  onRenewed,
}: {
  store: InstancesStore
  formOpenRef: { current: boolean }
  onRenewed: (session: Session) => boolean
}) {
  const opener = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  // A create is in flight: the form stays open with it, as 17b's does.
  const sendingRef = useRef(false)
  useEffect(() => {
    formOpenRef.current = open
    return () => {
      formOpenRef.current = false
    }
  }, [open, formOpenRef])

  /** Cancel, or the opener pressed again: the form goes and the focus returns
   * to the opener (17b.2). */
  function close() {
    if (sendingRef.current) return
    setOpen(false)
    opener.current?.focus()
  }

  return (
    <>
      <button
        ref={opener}
        type="button"
        className="ot-add"
        aria-expanded={open}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <Icon name="plus" />
        <span className="visually-hidden">{t('instances-new')}</span>
      </button>
      {open && (
        <CreateForm
          store={store}
          sendingRef={sendingRef}
          onClose={close}
          onRenewed={onRenewed}
        />
      )}
    </>
  )
}

/** The field of the create form: its label, its control, and the hint written
 * under them (16 17c.1: the form's two fields say all there is to say, so the
 * hint is a line, not a toggle the Tab order gains). The hint is undefined for
 * a control that is not there: no line describes a select the field does not
 * show (17c review A4). */
function NewField({
  id,
  label,
  hint,
  error,
  children,
}: {
  id: string
  label: string
  hint: string | undefined
  /** The refusal's text under the control, when there is one. */
  error: string | undefined
  children: ReactNode
}) {
  return (
    <div className="field">
      <div className="field-label">
        <label htmlFor={id}>{label}</label>
      </div>
      <div className="field-control">{children}</div>
      {hint === undefined ? null : <Hint id={`${id}-hint`} text={hint} open />}
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
    </div>
  )
}

/** What a create form's control's tree names: its hint, then its error. */
function fieldDescribed(id: string, error: string | undefined): string {
  return error === undefined ? `${id}-hint` : `${id}-hint ${id}-error`
}

/** The form itself, mounted while it is open (16 17c.1a, 17c.2 to 17c.5): the
 * Name, the Instance profile the pool lists, the note, Create and Cancel,
 * the status line and the alert place. */
function CreateForm({
  store,
  sendingRef,
  onClose,
  onRenewed,
}: {
  store: InstancesStore
  /** Set while the POST runs, read by the close. */
  sendingRef: { current: boolean }
  onClose: () => void
  onRenewed: (session: Session) => boolean
}) {
  const uid = useId()
  const titleId = `${uid}-title`
  const idField = `${uid}-id`
  const profileField = `${uid}-profile`
  // undefined while the pool read is awaited (17c.2).
  const [pool, setPool] = useState<ProfileIds | undefined>(undefined)
  const [label, setLabel] = useState('')
  const [profile, setProfile] = useState('')
  const [errors, setErrors] = useState<{ label?: string; profile?: string }>({})
  const [status, setStatus] = useState('')
  const [sending, setSending] = useState(false)
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The sign-in in the form's dialog (17c.5, as 17b.5).
  const [asking, setAsking] = useState(false)

  // The pool the select lists, read once when the form opens, and the focus to
  // the ID (17c.1).
  useEffect(() => {
    let live = true
    document.getElementById(idField)?.focus()
    void readInstanceProfileIds().then((p) => {
      if (live) setPool(p)
    })
    return () => {
      live = false
    }
  }, [idField])
  // The form grows when the pool answers, so it is revealed once the read has
  // settled, the pool or its failure (brief 117, FV117.2).
  const settled = pool !== undefined
  useEffect(() => {
    if (settled)
      revealForm(document.getElementById(titleId)?.closest('form') ?? null)
  }, [settled, titleId])

  /** Every instance profile with a name, in the pool's order (26.15: no "free"
   * rule). A profile whose name could not be read is not offered (28 V2b.3). */
  const engines = useEngines()
  const options =
    pool !== undefined && 'ids' in pool
      ? pool.ids.flatMap((one) =>
          one in pool.names
            ? [
                {
                  id: one,
                  name: engineLabel(
                    engines,
                    pool.names[one] ?? one,
                    pool.engines[one] ?? LLAMA,
                  ),
                },
              ]
            : [],
        )
      : []
  /** Nothing to pick: the select is not there, so Create cannot act. */
  const pickable = options.length > 0
  /** Profiles are listed but none has a name to show (28 V2c.3). */
  const unreadable =
    pool !== undefined && 'ids' in pool && pool.ids.length > 0 && !pickable

  function readPoolAgain() {
    void readInstanceProfileIds().then(setPool)
  }

  // Brief 119: the field's Read again. The button keeps the focus and is held
  // while the read runs; the answer then moves the focus to what replaces it.
  const [again, setAgain] = useState(false)
  const againRef = useRef(false)
  const refocus = useRef(false)
  const wordsId = `${uid}-pool-words`
  const poolSignInId = `${uid}-pool-sign-in`
  function pressReadAgain() {
    if (againRef.current) return
    againRef.current = true
    refocus.current = true
    setAgain(true)
    void readInstanceProfileIds().then((p) => {
      againRef.current = false
      setAgain(false)
      setPool(p)
    })
  }
  useEffect(() => {
    if (!refocus.current || pool === undefined) return
    refocus.current = false
    if ('failed' in pool) {
      if (pool.signIn) document.getElementById(poolSignInId)?.focus()
      else if (!pool.retry) document.getElementById(wordsId)?.focus()
    } else if (pickable) document.getElementById(profileField)?.focus()
    else if (!unreadable) document.getElementById(wordsId)?.focus()
  }, [pool, pickable, unreadable, profileField, poolSignInId, wordsId])

  /** Create, the client checks first (17c.3): an empty option answers under its
   * field, and nothing is sent. The Name is the bff's word (28 V2c.3). */
  function create() {
    if (sendingRef.current) return
    if (profile === '') {
      // The error is in the DOM, and names the field, before the focus lands.
      flushSync(() => setErrors({ profile: t('field-error-required') }))
      document.getElementById(profileField)?.focus()
      return
    }
    setErrors({})
    void send(label.replace(/^[ \t]+|[ \t]+$/g, ''), profile)
  }

  async function send(trimmed: string, instanceProfile: string) {
    sendingRef.current = true
    setSending(true)
    setAlert(null)
    setStatus(t('create-creating'))
    // The instance takes the engine of the profile picked (98.6).
    const engine =
      pool !== undefined && 'engines' in pool
        ? (pool.engines[instanceProfile] ?? LLAMA)
        : LLAMA
    let answer: Reply | undefined
    try {
      answer = await call('/api/instances', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(
          trimmed === ''
            ? { engine, instanceProfile }
            : { engine, instanceProfile, label: trimmed },
        ),
      })
    } catch {
      answer = undefined
    }
    // A 201 keeps the form sending until the page leaves: a second submit would
    // create a second instance (28 V2c.4).
    if (answer?.ok !== true) {
      sendingRef.current = false
      setSending(false)
      setStatus('')
    }
    const reply = answer
    if (reply === undefined) {
      setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    if (reply.ok) {
      // The id the 201 answers is the record's (the manager may draw another
      // than the one typed), and the port it gives is that record's address
      // (26.15): the list read again, then the new instance's page under that
      // id, whatever that read answers (17c.4), shows it. A 201 with no string
      // id opens no page: the list is read again and the form closes (28 V2c.4).
      const body = reply.body
      const drawn =
        typeof body === 'object' && body !== null
          ? (body as { id?: unknown }).id
          : undefined
      if (typeof drawn !== 'string' || drawn === '') {
        // The form closes, and the list says whether the instance is there.
        await store.fresh()
        sendingRef.current = false
        onClose()
        return
      }
      const port =
        typeof body === 'object' && body !== null
          ? (body as { port?: unknown }).port
          : undefined
      if (typeof port === 'number') store.remember(drawn, port)
      await store.fresh()
      window.location.hash = instanceHref(drawn)
      return
    }
    if (sessionEnded(reply)) {
      setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    const key = apiError(reply.body)?.key
    if (key === 'client-unavailable' || key === 'client-timeout') {
      // The manager did not answer: the list read again says whether the
      // instance is there (17c.5).
      setAlert({ text: t('create-unknown'), signIn: false })
      void store.fresh()
      return
    }
    const refusal = refusalOf(reply.body, CREATE_REFUSALS)
    if (refusal !== undefined && refusal.field === 'label') {
      flushSync(() => setErrors({ label: refusal.text }))
      document.getElementById(idField)?.focus()
      return
    }
    setAlert({
      text:
        refusal?.text ??
        (reply.status === 422 && key !== undefined
          ? t('api-other', key)
          : t('request-failed')),
      signIn: false,
    })
    // The profile that was chosen may have left the pool (17c.5).
    if (key === 'no-instance-profile-named') readPoolAgain()
  }

  /** A sign-in in the form's dialog: the form keeps what was typed and the
   * focus returns to Create; nothing is sent again (17b.5). The pool the new
   * session can read is read again, so the select arrives with it
   * (17c.2, 17c review R2). */
  function renewed(session: Session) {
    const kept = onRenewed(session)
    if (kept) readPoolAgain()
    flushSync(() => {
      setAsking(false)
      if (kept) setAlert(null)
    })
    if (!kept) return
    document.getElementById(profileField)?.focus()
  }

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById(profileField)?.focus()
  }

  const readAgainButton = (
    <button
      type="button"
      className="secondary"
      aria-disabled={again ? 'true' : undefined}
      onClick={pressReadAgain}
    >
      {t('read-again')}
    </button>
  )

  return (
    <>
      <form
        className="form-in-place"
        aria-labelledby={titleId}
        onSubmit={(e) => {
          e.preventDefault()
          create()
        }}
        onKeyDown={(e) => {
          // Escape closes the form, as Cancel does; not while a create runs.
          if (e.key === 'Escape' && !sendingRef.current) onClose()
        }}
      >
        <h3 id={titleId}>{t('instances-new-title')}</h3>
        <NewField
          id={idField}
          label={t('profile-name-label')}
          hint={t('instance-new-name-hint')}
          error={errors.label}
        >
          <input
            id={idField}
            type="text"
            value={label}
            spellCheck={false}
            autoCorrect="off"
            autoComplete="off"
            aria-describedby={fieldDescribed(idField, errors.label)}
            aria-invalid={errors.label === undefined ? undefined : true}
            onChange={(e) => {
              setLabel(e.target.value)
              setErrors((prev) =>
                prev.label === undefined ? prev : { ...prev, label: undefined },
              )
            }}
          />
        </NewField>
        <NewField
          id={profileField}
          label={t('instance-new-instance-profile')}
          hint={pickable ? t('instance-new-instance-profile-hint') : undefined}
          error={errors.profile}
        >
          {pool === undefined ? (
            <p role="status">{t('instance-new-loading')}</p>
          ) : 'failed' in pool || unreadable ? (
            <>
              <p id={wordsId} role="status" tabIndex={-1}>
                {again
                  ? t('instance-new-loading')
                  : 'failed' in pool
                    ? pool.failed
                    : t('instance-profiles-failed')}
              </p>
              {'failed' in pool && pool.signIn && (
                <button
                  id={poolSignInId}
                  type="button"
                  className="secondary"
                  onClick={() => setAsking(true)}
                >
                  {t('session-sign-in')}
                </button>
              )}
              {('failed' in pool ? pool.retry : true) && readAgainButton}
            </>
          ) : (
            <>
              {pickable && (
                <select
                  id={profileField}
                  value={profile}
                  aria-describedby={fieldDescribed(
                    profileField,
                    errors.profile,
                  )}
                  aria-invalid={errors.profile === undefined ? undefined : true}
                  onChange={(e) => {
                    setProfile(e.target.value)
                    setErrors((prev) =>
                      prev.profile === undefined
                        ? prev
                        : { ...prev, profile: undefined },
                    )
                  }}
                >
                  <option value="">
                    {t('instance-new-instance-profile-choose')}
                  </option>
                  {options.map((one) => (
                    <option key={one.id} value={one.id}>
                      {one.name}
                    </option>
                  ))}
                </select>
              )}
              {!pickable && (
                <>
                  <p id={wordsId} tabIndex={-1}>
                    {t('instance-new-no-instance-profile')}
                  </p>
                  <p>
                    <a href="#/profiles/instance">
                      {t('instance-new-profiles-link')}
                    </a>
                  </p>
                </>
              )}
            </>
          )}
        </NewField>
        <p>{t('instance-new-note')}</p>
        {status !== '' && (
          <p role="status" className="save-status">
            {status}
          </p>
        )}
        {alert !== null && <p role="alert">{alert.text}</p>}
        {alert?.signIn && (
          <button
            type="button"
            className="secondary"
            onClick={() => setAsking(true)}
          >
            {t('session-sign-in')}
          </button>
        )}
        <div className="save-actions">
          <button
            type="submit"
            className="primary"
            aria-disabled={sending || !pickable ? 'true' : undefined}
          >
            {t('create-button')}
          </button>
          <button
            type="button"
            className="secondary"
            aria-disabled={sending ? 'true' : undefined}
            onClick={onClose}
          >
            {t('create-cancel')}
          </button>
        </div>
      </form>
      {asking && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={renewed}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </>
  )
}

/**
 * The tags already used, in the order of the lists they are read from
 * (brief 15 section 5, slice C2, decision 10): the two tag lists of every
 * instance of the list read `list` (the union and the instance's own, section
 * 0: the list answers the union alone when the instance has no tags of its
 * own, so both are read), then the `tags` of every server profile of the read
 * `profiles`. The tags `shown` are left out, as this instance already shows
 * them, and a tag of two rows is kept once. A reply that is not the list it
 * promises, and a read that failed, answer nothing.
 */
export function readInstanceTagSuggestions(
  list: Answer,
  profiles: unknown,
  shown: string[],
): string[] {
  const used: string[] = []
  const add = (tag: unknown) => {
    if (
      typeof tag === 'string' &&
      tag !== '' &&
      !shown.includes(tag) &&
      !used.includes(tag)
    )
      used.push(tag)
  }
  if (Array.isArray(list)) {
    for (const instance of list)
      for (const tags of [instance.tags, instance.instanceTags])
        if (Array.isArray(tags)) tags.forEach(add)
  }
  if (Array.isArray(profiles)) {
    for (const profile of profiles)
      if (isRecord(profile) && Array.isArray(profile.tags))
        profile.tags.forEach(add)
  }
  return used
}
