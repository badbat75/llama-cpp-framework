// The parts the three pages of the Settings group share (fe/briefs/36-settings.md,
// slices NS3, NS3b): one GET /api/settings at every arrival and at each Read
// again, the failure and its Read again, a setting's value row, and the notes
// after a value list. Each page keeps its layout and its own body check: a page
// fails only on a part it shows (NS3b.3).
import { useEffect, useRef, useState, type ReactNode } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { Icon } from './Icon.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'
import { Value } from './Value.tsx'

/** One setting as the bff sends it: the file's line, what the reader uses, and
 * why the file's value is refused, each null when there is none. */
export type Setting = {
  value: string | null
  effective: string | null
  reason: { key: string; args: string[] } | null
  /** The default the node uses when the file has no line (brief 55, NS4c.1),
   * null when the read carries none. */
  default: string | null
  /** True on a Windows node: the bff's `windows: true` on the
   * `node.models-dir` row (brief 125). Absent or false elsewhere. */
  windows?: boolean
  /** The revision the read carried (brief 66, BL5s): a converted Bind row has
   * one and its `value` is null, so a save sends the revision as its
   * `expected` (LO5). Absent when the row carries none. */
  revision?: string
}

const text = (v: unknown): string | null | undefined =>
  v === null || typeof v === 'string' ? v : undefined

/** `v` read as a setting, null when it is not one. A `default` of another type
 * than a string, null or absent fails the read (55 NS4c.1), and so does a
 * `windows` that is neither a boolean nor absent (125 MW125.2). A `revision` of
 * another shape than a string reads as absent, as `bindFieldsOf` reads the
 * choice fields (brief 66, BL5s). */
export function settingIn(v: unknown): Setting | null {
  if (!isRecord(v)) return null
  const value = text(v.value)
  const effective = text(v.effective)
  const fallback = text(v.default)
  if (value === undefined || effective === undefined) return null
  if (fallback === undefined && v.default !== undefined) return null
  if (v.windows !== undefined && typeof v.windows !== 'boolean') return null
  let reason: Setting['reason'] = null
  if (v.reason !== null) {
    const found = apiError(v.reason)
    if (found === null) return null
    reason = found
  }
  return {
    value,
    effective,
    reason,
    default: fallback ?? null,
    ...(v.windows === true ? { windows: true } : {}),
    ...(typeof v.revision === 'string' ? { revision: v.revision } : {}),
  }
}

/** The texts of the refusals a setting's file value can carry; any other key
 * is shown with api-other. */
const REASONS: Record<string, (args: string[]) => string> = {
  'engine-ports-invalid': (args) => t('api-engine-ports-invalid', ...args),
  'node-listen-invalid': (args) => t('api-node-listen-invalid', ...args),
  'node-file-unreadable': (args) => t('api-node-file-unreadable', ...args),
  'node-models-dir-refused': (args) =>
    t('api-node-models-dir-refused', ...args),
  'session-idle-invalid': (args) => t('settings-session-refused', ...args),
}

/** A default box's label that says the default (brief 133): the figure and its
 * unit, `default (15 min)`. */
export function defaultIs(figure: string, unit: string): string {
  return t('settings-default-is', `${figure} ${unit}`)
}

function reasonText({ key, args }: { key: string; args: string[] }): string {
  return Object.hasOwn(REASONS, key) ? REASONS[key]!(args) : t('api-other', key)
}

/** True of `ip:port` whose host is a loopback address (127.0.0.0/8, ::1). */
export function loopback(address: string | null): boolean {
  if (address === null) return false
  const host = address
    .slice(0, address.lastIndexOf(':'))
    .replace(/^\[|\]$/g, '')
  return /^127(\.\d{1,3}){3}$/.test(host) || host === '::1'
}

/** The dd of a setting: the value as sent in monospace, with (default) after it
 * when the file says nothing, or the muted Unknown when nothing is in use. */
export function SettingDd({ setting }: { setting: Setting }) {
  return setting.effective !== null && setting.value === null ? (
    <dd>
      <span className="mono">{setting.effective}</span>{' '}
      <span className="muted">{t('settings-default')}</span>
    </dd>
  ) : (
    <Value value={setting.effective} />
  )
}

/** One setting as a value list of its own. */
export function Row({ label, setting }: { label: string; setting: Setting }) {
  return (
    <dl className="assets">
      <dt>{label}</dt>
      <SettingDd setting={setting} />
    </dl>
  )
}

/** The refusal of a setting's file value, after its value list: a notice, not
 * an alert (nobody acted). Nothing when the value is accepted. */
export function Notice({ reason }: { reason: Setting['reason'] }) {
  return reason === null ? null : (
    <p className="notice">
      <Icon name="triangle-alert" />
      <span>{reasonText(reason)}</span>
    </p>
  )
}

/** The notes after an address's value list: the loopback note, then the
 * refusal. The loopback note describes the saved value, so it shows only
 * while the section is clean (64 LO.7): while the field holds another value
 * the note would describe the value the field no longer holds. The refusal
 * is about the file, not the value, so it stays while the section is dirty. */
export function Notes({
  setting,
  dirty,
}: {
  setting: Setting
  /** The section holds an edit the page has not read (64 LO.7). */
  dirty: boolean
}) {
  return (
    <>
      {!dirty && loopback(setting.effective) && (
        <p className="intro">{t('instance-address-local')}</p>
      )}
      <Notice reason={setting.reason} />
    </>
  )
}

/** The read's outcome: the body the page checked, or the one of two failures. */
type Read<T> = { body: T } | { unavailable: boolean }

/** A read's answer with the id of the read that produced it: the id tells the
 * focus effect which answer a Read again click asked for. */
type Answer<T> = { id: number; result: Read<T> }

async function readPage<T>(
  check: (body: unknown) => T | null,
  onSignedOut: (reason: SignedOut) => void,
): Promise<Read<T> | null> {
  try {
    const reply = await call('/api/settings')
    const revoked = sessionRevoked(reply)
    if (sessionEnded(reply) || revoked) {
      onSignedOut(revoked ? 'revoked' : 'ended')
      return null
    }
    if (!reply.ok)
      return {
        unavailable: apiError(reply.body)?.key === 'client-unavailable',
      }
    const body = check(reply.body)
    return body === null ? { unavailable: false } : { body }
  } catch {
    return { unavailable: false }
  }
}

/** A settings page: its heading, the read at arrival, the loading state, the
 * failure with Read again, and `children` once the body checked. */
export function SettingsPage<T>({
  title,
  check,
  onSignedOut,
  failed,
  after,
  children,
}: {
  title: string
  /** What stands under a failed read, on a line of its own. */
  failed?: ReactNode
  /** What follows the page's read, whatever it says. */
  after?: ReactNode
  /** The page's body check: the body it shows, or null when a part it shows is
   * missing or malformed. */
  check: (body: unknown) => T | null
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
  children: (body: T) => ReactNode
}) {
  // undefined while the read is open.
  const [read, setRead] = useState<Answer<T> | undefined>(undefined)
  const live = useRef(true)
  const box = useRef<HTMLDivElement>(null)
  // The id of the read a Read again click started (0 when no click asked for
  // one): its button is gone while the read is open, so the focus is placed
  // when that answer lands, and no other read takes the flag.
  const refocus = useRef(0)
  const nextId = useRef(0)

  /** Starts one read, answers it with its id; returns the id. */
  const load = () => {
    const id = ++nextId.current
    void readPage(check, onSignedOut).then((r) => {
      if (live.current && r !== null) setRead({ id, result: r })
    })
    return id
  }

  useEffect(() => {
    live.current = true
    const id = ++nextId.current
    void readPage(check, onSignedOut).then((r) => {
      if (live.current && r !== null) setRead({ id, result: r })
    })
    return () => {
      live.current = false
    }
  }, [check, onSignedOut])

  useEffect(() => {
    if (read === undefined || read.id !== refocus.current) return
    refocus.current = 0
    if (document.activeElement !== document.body) return
    if ('body' in read.result) focusHeading()
    else box.current?.querySelector('button')?.focus()
  }, [read])

  return (
    <>
      <PageHeading text={title} />
      {read === undefined ? (
        <Loading text={t('settings-loading')} shape={<Lines n={3} />} />
      ) : 'body' in read.result ? (
        children(read.result.body)
      ) : (
        <>
          <p>
            {read.result.unavailable
              ? t('api-client-unavailable')
              : t('settings-failed')}
          </p>
          <div ref={box}>
            <ReadAgain
              onRead={async () => {
                setRead(undefined)
                refocus.current = load()
              }}
            />
          </div>
          {failed}
        </>
      )}
      {after}
    </>
  )
}
