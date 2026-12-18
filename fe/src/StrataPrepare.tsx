// The prepare card of a llama.cpp model profile for Strata (fe/briefs/99-strata-prepare.md,
// S8d6a, criteria 99.3 to 99.12): read before one button. It scans the profile once
// (GET /api/strata/scan), shows what Strata found and what is missing, the two
// switches, what will be written, the name and where it goes, and starts the prepare
// (POST /api/strata/prepare). It is one component for the Add form of a Strata instance
// profile and the llama.cpp model page; the page decides what a started prepare does.
import { useCallback, useEffect, useId, useRef, useState } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import { FieldError } from './Field.tsx'
import { offerStart } from './DownloadPanel.tsx'
import { fileSize } from './ModelSource.tsx'
import { STRATA } from './engines.ts'
import { SignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** A file or a missing file of a build's scan (api-contract.md). */
type Item = { role: string; name: string; bytes: number | null }
type Build = {
  family: string
  title: string
  custom: boolean
  canStart: boolean
  files: Item[]
  missing: Item[]
  optionalMissing: Item[]
  prepared: Array<{ what: string; name: string; bytes: number | null }>
}
/** A refusal's words and what the card does with it (99.11, 99.12). */
type Words = { text: string; field: boolean; retry: boolean; signIn: boolean }
type Scan =
  | { kind: 'loading' }
  | { kind: 'builds'; builds: Build[]; problems: string[]; catalog: string[] }
  | { kind: 'refused'; words: Words }

/** The job the start answered, or null when the manager did not answer in time. */
export type Started = { job: string; name: string } | null

function words(text: string, extra: Partial<Words> = {}): Words {
  return { text, field: false, retry: false, signIn: false, ...extra }
}

function numberOf(value: unknown): number | null {
  return typeof value === 'number' ? value : null
}

function itemsOf(value: unknown): Item[] {
  if (!Array.isArray(value)) return []
  return value.flatMap((row) =>
    isRecord(row) &&
    typeof row.role === 'string' &&
    typeof row.name === 'string'
      ? [{ role: row.role, name: row.name, bytes: numberOf(row.bytes) }]
      : [],
  )
}

function buildOf(value: unknown): Build[] {
  if (
    !isRecord(value) ||
    typeof value.title !== 'string' ||
    typeof value.family !== 'string' ||
    typeof value.canStart !== 'boolean'
  )
    return []
  const prepared = Array.isArray(value.prepared)
    ? value.prepared.flatMap((row) =>
        isRecord(row) &&
        typeof row.what === 'string' &&
        typeof row.name === 'string'
          ? [{ what: row.what, name: row.name, bytes: numberOf(row.bytes) }]
          : [],
      )
    : []
  return [
    {
      family: value.family,
      title: value.title,
      custom: value.custom === true,
      canStart: value.canStart,
      files: itemsOf(value.files),
      missing: itemsOf(value.missing),
      optionalMissing: itemsOf(value.optionalMissing),
      prepared,
    },
  ]
}

/** The role's word of a file (99.5). */
function roleWords(role: string): string {
  switch (role) {
    case 'model':
      return t('prepare-role-model')
    case 'shard1':
      return t('prepare-role-shard1')
    case 'shard2':
      return t('prepare-role-shard2')
    case 'ple':
      return t('prepare-role-ple')
    case 'mtp':
      return t('prepare-role-mtp')
    case 'vision':
      return t('prepare-role-vision')
    default:
      return role
  }
}

/** The reason Strata's scan gave, by its key (checks.rs `scan_reason`); a key the
 *  page does not know is shown as it is. */
function reasonWords(key: string, code: string): string {
  switch (key) {
    case 'strata-scan-why-exit':
      return t('strata-scan-why-exit', code)
    case 'strata-scan-why-signal':
      return t('strata-scan-why-signal')
    case 'strata-scan-why-answer':
      return t('strata-scan-why-answer')
    case 'strata-scan-why-cap':
      return t('strata-scan-why-cap')
    case 'strata-scan-why-bound':
      return t('strata-scan-why-bound')
    case 'strata-scan-why-start':
      return t('strata-scan-why-start')
    case 'strata-scan-why-unsafe':
      return t('strata-scan-why-unsafe')
    case 'strata-scan-why-rollback':
      return t('strata-scan-why-rollback')
    default:
      return key
  }
}

/** The words of a 422 the manager keyed, or null for a key the page does not map. */
function keyedWords(key: string, args: string[]): string | null {
  const [first = '', second = ''] = args
  switch (key) {
    case 'no-model-profile-named':
      return t('api-no-model-profile-named', first)
    case 'strata-profile-no-model':
      return t('api-strata-profile-no-model', first)
    case 'strata-backend-ambiguous':
      return t('api-strata-backend-ambiguous', first)
    case 'strata-model-path-bad':
      return t('api-strata-model-path-bad', first)
    case 'unknown-engine':
      return t('api-unknown-engine', first)
    case 'strata-scan-nothing':
      return t('api-strata-scan-nothing', reasonWords(first, second))
    case 'strata-scan-failed':
      return t('api-strata-scan-failed', reasonWords(first, second))
    case 'strata-build-unknown':
      return t('api-strata-build-unknown')
    case 'strata-files-missing':
      return t('api-strata-files-missing')
    case 'strata-instance-profile-unknown':
      return t('api-strata-instance-profile-unknown', first)
    default:
      return null
  }
}

/** The refusal of a read or a start (99.11, 99.12). `scan` names the read: its
 *  transient answers offer Scan again; the start's offer it for a stale build. */
function refusalOf(reply: Reply, scan: boolean): Words {
  if (sessionEnded(reply))
    return words(t('session-ended-retry'), { signIn: true })
  if (sessionRevoked(reply)) return words(t('session-revoked'))
  if (reply.status === 503)
    return words(t('api-client-unavailable'), { retry: scan })
  const error = apiError(reply.body)
  if (error === null) return words(t('request-failed'))
  if (!scan && reply.status === 409 && error.key === 'model-profile-name-taken')
    return words(t('api-model-profile-name-taken', error.args[0] ?? ''), {
      field: true,
    })
  if (!scan && reply.status === 422 && error.key === 'invalid-model-profile-id')
    return words(t('api-invalid-model-profile-id', error.args[0] ?? ''), {
      field: true,
    })
  if (reply.status === 409 && error.key === 'download-busy')
    return words(t('api-download-busy'))
  if (reply.status !== 422) return words(t('request-failed'))
  const text = keyedWords(error.key, error.args)
  if (text === null) return words(t('api-other', error.key))
  const retry = scan
    ? error.key === 'strata-scan-failed' || error.key === 'strata-scan-nothing'
    : error.key === 'strata-build-unknown' ||
      error.key === 'strata-files-missing'
  return words(text, { retry })
}

/** One read of the scan of `profile` (99.3). */
async function readScan(profile: string): Promise<Scan> {
  let reply: Reply
  try {
    reply = await call(
      `/api/strata/scan?profile=${encodeURIComponent(profile)}`,
    )
  } catch {
    return { kind: 'refused', words: words(t('request-failed')) }
  }
  if (!reply.ok) return { kind: 'refused', words: refusalOf(reply, true) }
  const body = isRecord(reply.body) ? reply.body : null
  if (body === null || !Array.isArray(body.builds))
    return { kind: 'refused', words: words(t('request-failed')) }
  return {
    kind: 'builds',
    builds: body.builds.flatMap(buildOf),
    catalog: Array.isArray(body.catalog)
      ? body.catalog.filter(
          (c): c is string => typeof c === 'string' && c.trim() !== '',
        )
      : [],
    problems: Array.isArray(body.problems)
      ? body.problems.filter((p): p is string => typeof p === 'string')
      : [],
  }
}

/** The job a start answered is offered to the Download panel (99.10). Called from
 *  the event that carries the answer, never from a state updater. */
export function offerPrepared(started: Started): void {
  if (started !== null)
    offerStart({
      job: started.job,
      name: started.name,
      repo: '',
      engine: STRATA,
    })
}

/** The panel's signal after a start the card made: a confirmed start counts as one
 *  (48.4). */
export function signalPrepared(
  prev: { count: number; confirmed: number },
  started: Started,
): { count: number; confirmed: number } {
  return {
    count: prev.count + 1,
    confirmed: prev.confirmed + (started === null ? 0 : 1),
  }
}

export default function StrataPrepare({
  profile,
  name,
  instance,
  focusTitle = false,
  savedNote = false,
  onCancel,
  onPrepared,
  onBusy,
  keptName,
  onNameTyped,
}: {
  /** The llama.cpp model profile to prepare, and its name (or its id). */
  profile: string
  name: string
  /** The Strata instance profile of the Add form; none on the model page (99.9). */
  instance?: { id: string; name: string }
  /** The heading takes the focus when the card opens from the model page (99.2). */
  focusTitle?: boolean
  /** The profile has unsaved edits: Strata scans the saved file (99.2). */
  savedNote?: boolean
  onCancel: () => void
  /** The start the manager answered (its job), or null when it did not answer in
   *  time: the page shows the panel and reads the jobs (99.10). */
  onPrepared: (started: Started) => void
  /** The start is in flight: the Add form keeps Escape from closing it. */
  onBusy?: (busy: boolean) => void
  /** The name typed before the card was last closed, and the callback that keeps
   *  what is typed in the form (99.1: a choice again brings it back). */
  keptName?: string
  onNameTyped?: (text: string) => void
}) {
  const uid = useId()
  const title = useRef<HTMLHeadingElement>(null)
  const nameField = useRef<HTMLInputElement>(null)
  const startButton = useRef<HTMLButtonElement>(null)
  const reads = useRef(0)
  const inFlight = useRef(false)
  const [scan, setScan] = useState<Scan>({ kind: 'loading' })
  const [pick, setPick] = useState(0)
  const [mtpOn, setMtpOn] = useState(true)
  // null until the user switches it: the picture reader is on when its file was found.
  const [visionChoice, setVisionChoice] = useState<boolean | null>(null)
  const [typed, setTyped] = useState(keptName ?? name)
  const [nameError, setNameError] = useState('')
  const [starting, setStarting] = useState(false)
  const [alert, setAlert] = useState<Words | null>(null)
  const [asking, setAsking] = useState(false)

  const run = useCallback(async () => {
    const mine = ++reads.current
    const answer = await readScan(profile)
    if (mine === reads.current) {
      setScan(answer)
      setPick(0)
    }
  }, [profile])

  useEffect(() => {
    void run()
  }, [run])

  useEffect(() => {
    if (focusTitle) title.current?.focus()
  }, [focusTitle])

  function scanAgain() {
    setAlert(null)
    setScan({ kind: 'loading' })
    void run()
  }

  const builds = scan.kind === 'builds' ? scan.builds : []
  const build = builds[pick] ?? null
  const hasVision = build?.files.some((f) => f.role === 'vision') ?? false
  const visionOn = hasVision && (visionChoice ?? true)
  const mtpSize =
    build?.optionalMissing.find((m) => m.role === 'mtp')?.bytes ?? null
  const known = [
    ...(build?.prepared.map((p) => p.bytes) ?? []),
    mtpOn ? mtpSize : null,
  ].filter((bytes): bytes is number => bytes !== null)
  const missing = build?.missing ?? []
  const blocked = build !== null && (missing.length > 0 || !build.canStart)
  // A build outside Strata's catalog: nothing to choose for a start that cannot
  // happen (112 SA112.6).
  const outside =
    build !== null && build.custom && !build.canStart && missing.length === 0
  const missingId = `${uid}-missing`
  const cannotId = `${uid}-cannot`
  const mtpHintId = `${uid}-mtp-hint`
  const visionHintId = `${uid}-vision-hint`
  const nameId = `${uid}-name`
  const foundId = `${uid}-found`
  const nameHintId = `${uid}-name-hint`
  const nameErrorId = `${uid}-name-error`
  const [missingBefore, missingAfter] = t('prepare-missing-next').split(
    t('prepare-models-link'),
  )
  const catalog = scan.kind === 'builds' ? scan.catalog : []
  const [outsideBefore, outsideAfter] = (
    catalog.length > 0
      ? t('prepare-outside-catalog-next')
      : t('prepare-outside-catalog-next-none')
  ).split(t('prepare-models-link'))

  let statusText = ''
  if (scan.kind === 'loading') statusText = t('prepare-scanning', name)
  else if (scan.kind === 'builds')
    statusText =
      builds.length === 0
        ? t('prepare-nothing')
        : builds.length === 1
          ? outside
            ? t('prepare-scanned-outside', builds[0]!.title)
            : t('prepare-scanned', builds[0]!.title)
          : t('prepare-scanned-many', String(builds.length))

  async function start() {
    if (inFlight.current || build === null || blocked) return
    const sent = typed.trim()
    if (sent === '') {
      // 99.9: a blank name is refused here, before any send.
      setNameError(t('api-invalid-model-profile-id', typed))
      nameField.current?.focus()
      return
    }
    inFlight.current = true
    setStarting(true)
    onBusy?.(true)
    setAlert(null)
    setNameError('')
    const body: Record<string, unknown> = {
      profile,
      build: pick,
      name: sent,
      mtp: mtpOn,
      vision: visionOn,
      ...(instance === undefined ? {} : { instanceProfile: instance.id }),
    }
    let reply: Reply | null
    try {
      reply = await call('/api/strata/prepare', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      })
    } catch {
      reply = null
    }
    if (reply === null) {
      setAlert(words(t('request-failed')))
    } else if (reply.status === 504) {
      // 99.10: the outcome is open; the page reads the jobs at once.
      setAlert(words(t('prepare-start-unknown')))
      onPrepared(null)
    } else if (reply.ok) {
      const job =
        isRecord(reply.body) && typeof reply.body.job === 'string'
          ? reply.body.job
          : null
      if (job === null) setAlert(words(t('request-failed')))
      else onPrepared({ job, name: sent })
    } else {
      const refusal = refusalOf(reply, false)
      if (refusal.field) {
        setNameError(refusal.text)
        nameField.current?.focus()
      } else {
        setAlert(refusal)
        startButton.current?.focus()
      }
    }
    inFlight.current = false
    setStarting(false)
    onBusy?.(false)
  }

  // The card's own refusal of the scan replaces the builds (99.12).
  const scanRefusal = scan.kind === 'refused' ? scan.words : null
  const whats = new Intl.ListFormat('en').format(
    build?.prepared.map((item) => item.what) ?? [],
  )
  const writes =
    known.length > 0 ? known.reduce((sum, bytes) => sum + bytes, 0) : null

  return (
    <div className="strata-prepare">
      <h3 ref={title} tabIndex={-1}>
        {t('prepare-title', name)}
      </h3>
      {savedNote && <p className="muted">{t('prepare-saved-note')}</p>}
      <p role="status">{statusText}</p>
      {scan.kind === 'builds' && builds.length === 0 && (
        <>
          {scan.problems.length > 0 && (
            <ul>
              {scan.problems.slice(0, 3).map((problem, i) => (
                <li key={i}>{problem}</li>
              ))}
            </ul>
          )}
        </>
      )}
      {builds.length > 1 && (
        <fieldset>
          <legend>{t('prepare-build-legend')}</legend>
          {builds.map((one, i) => (
            <label key={i}>
              <input
                type="radio"
                name={`${uid}-build`}
                checked={i === pick}
                aria-disabled={starting || undefined}
                onChange={() => {
                  if (!starting) setPick(i)
                }}
              />{' '}
              <span>{one.title}</span>{' '}
              <span className="muted">{one.family}</span>
            </label>
          ))}
        </fieldset>
      )}
      {build !== null && build.custom && !outside && (
        <p className="muted">{t('prepare-custom')}</p>
      )}
      {outside && (
        <div className="notice">
          <div>
            <p>{t('prepare-outside-catalog')}</p>
            {catalog.length > 0 && (
              <>
                <p id={`${uid}-catalog`}>{t('prepare-outside-catalog-list')}</p>
                <ul aria-labelledby={`${uid}-catalog`}>
                  {catalog.map((title, i) => (
                    <li key={i}>{title}</li>
                  ))}
                </ul>
              </>
            )}
            <p>
              {outsideBefore}
              <a href="#/profiles/model">{t('prepare-models-link')}</a>
              {outsideAfter ?? ''}
            </p>
          </div>
        </div>
      )}
      {build !== null && build.files.length > 0 && (
        <>
          <p id={foundId} className="muted caption">
            {t('prepare-found')}
          </p>
          <ul aria-labelledby={foundId}>
            {build.files.map((file) => (
              <li key={file.name}>
                <span className="mono">{file.name}</span>
                <span className="muted">
                  {file.bytes === null
                    ? roleWords(file.role)
                    : t(
                        'prepare-file-meta',
                        roleWords(file.role),
                        fileSize(file.bytes),
                      )}
                </span>
              </li>
            ))}
          </ul>
        </>
      )}
      {missing.length > 0 && (
        <div className="notice" id={missingId}>
          {/* One block: the notice is a flex row, and its text, list and button
              stack in one column (99.6). */}
          <div>
            <p>{t('prepare-missing', String(missing.length))}</p>
            <ul>
              {missing.map((file) => (
                <li key={file.name}>
                  {t(
                    'prepare-missing-item',
                    file.name,
                    file.bytes === null
                      ? t('prepare-size-unknown')
                      : fileSize(file.bytes),
                  )}
                </li>
              ))}
            </ul>
            <p>
              {missingBefore}
              <a href="#/profiles/model">{t('prepare-models-link')}</a>
              {missingAfter ?? ''}
            </p>
            <button
              type="button"
              className="secondary"
              aria-disabled={starting || undefined}
              onClick={() => {
                if (!starting) scanAgain()
              }}
            >
              {t('prepare-scan-again')}
            </button>
          </div>
        </div>
      )}
      {build !== null && !outside && (
        <>
          <div className="field">
            <div className="field-control">
              <label>
                <input
                  type="checkbox"
                  role="switch"
                  checked={mtpOn}
                  aria-disabled={starting || undefined}
                  aria-describedby={mtpHintId}
                  onChange={() => {
                    if (!starting) setMtpOn(!mtpOn)
                  }}
                />{' '}
                {t('prepare-mtp')}
              </label>
              <p id={mtpHintId} className="muted">
                {t(
                  'prepare-mtp-hint',
                  mtpSize === null
                    ? t('prepare-size-unknown')
                    : fileSize(mtpSize),
                )}
              </p>
            </div>
          </div>
          <div className="field">
            <div className="field-control">
              <label>
                <input
                  type="checkbox"
                  role="switch"
                  checked={visionOn}
                  disabled={!hasVision}
                  aria-disabled={starting || undefined}
                  aria-describedby={visionHintId}
                  onChange={() => {
                    if (!starting) setVisionChoice(!visionOn)
                  }}
                />{' '}
                {t('prepare-vision')}
              </label>
              <p id={visionHintId} className="muted">
                {hasVision
                  ? t('prepare-vision-hint')
                  : t('prepare-vision-none')}
              </p>
            </div>
          </div>
          {(writes !== null || build.prepared.length > 0) && (
            <p className="muted">
              {writes !== null && t('prepare-writes', fileSize(writes))}
              {writes !== null && build.prepared.length > 0 && ' '}
              {build.prepared.length > 0 &&
                (build.prepared.length === 1
                  ? t('prepare-writes-what-one', whats)
                  : t('prepare-writes-what', whats))}
            </p>
          )}
          <div className="field">
            <div className="field-label">
              <label htmlFor={nameId}>{t('prepare-name')}</label>
            </div>
            <div className="field-control">
              <input
                id={nameId}
                ref={nameField}
                type="text"
                className="mono"
                spellCheck={false}
                autoComplete="off"
                value={typed}
                aria-disabled={starting || undefined}
                aria-invalid={nameError === '' ? undefined : true}
                aria-describedby={
                  nameError === '' ? nameHintId : `${nameHintId} ${nameErrorId}`
                }
                onChange={(e) => {
                  setTyped(e.target.value)
                  onNameTyped?.(e.target.value)
                  setNameError('')
                }}
                onKeyDown={(e) => {
                  // Enter starts nothing here: the card sits in the Add form, which
                  // would otherwise take the Enter as its submit (99.1).
                  if (e.key === 'Enter') e.preventDefault()
                }}
              />
              <p id={nameHintId} className="muted">
                {t('prepare-name-hint')}
              </p>
              {nameError !== '' && (
                <FieldError id={nameErrorId} text={nameError} alert />
              )}
            </div>
          </div>
          <p>
            {instance === undefined
              ? t('prepare-adds-to-none')
              : t('prepare-adds-to', instance.name)}
          </p>
          {!build.canStart && missing.length === 0 && (
            <p id={cannotId}>{t('prepare-cannot-start')}</p>
          )}
        </>
      )}
      {scanRefusal !== null && <p role="alert">{scanRefusal.text}</p>}
      {scanRefusal?.retry && (
        <button
          type="button"
          className="secondary"
          onClick={() => {
            if (!starting) scanAgain()
          }}
        >
          {t('prepare-scan-again')}
        </button>
      )}
      {scanRefusal?.signIn && (
        <button
          type="button"
          className="secondary"
          onClick={() => setAsking(true)}
        >
          {t('session-sign-in')}
        </button>
      )}
      <div className="save-actions">
        {build !== null && !outside && (
          <button
            type="button"
            ref={startButton}
            className="primary"
            aria-disabled={blocked || starting ? 'true' : undefined}
            aria-describedby={
              blocked ? (missing.length > 0 ? missingId : cannotId) : undefined
            }
            onClick={() => void start()}
          >
            {starting ? t('prepare-starting') : t('prepare-start')}
          </button>
        )}
        <button
          type="button"
          className="secondary"
          aria-disabled={starting || undefined}
          onClick={() => {
            if (!starting) onCancel()
          }}
        >
          {t('confirm-cancel')}
        </button>
      </div>
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.retry && (
        <button
          type="button"
          className="secondary"
          onClick={() => {
            if (!starting) scanAgain()
          }}
        >
          {t('prepare-scan-again')}
        </button>
      )}
      {alert?.signIn && (
        <button
          type="button"
          className="secondary"
          onClick={() => setAsking(true)}
        >
          {t('session-sign-in')}
        </button>
      )}
      {asking && (
        <SignInDialog
          onSignedIn={() => {
            setAsking(false)
            // 99.11: after a sign-in from the card, the focus returns to Prepare.
            startButton.current?.focus()
          }}
          onClose={() => setAsking(false)}
        />
      )}
    </div>
  )
}
