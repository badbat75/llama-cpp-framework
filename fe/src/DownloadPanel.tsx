// The Download panel of the Models list (fe/briefs/48-downloads-and-file-delete.md,
// section B, slice CM7b): the node's download jobs, read from GET /api/downloads
// once when the list has loaded, every 2 s while the job it shows runs or it
// shows the start a 202 offered (brief 50, 50.1), and after each of its own
// actions. The job it shows is the last of the jobs when that one
// runs, failed or was cancelled, a done job after this visit saw it running, or a
// job this visit saw running that the list no longer carries; a done or gone job
// stays until the page is left, and a start the manager answered leaves it: the
// reads that follow show the new job's state, failed or cancelled included, not
// only a running one. The panel is shown only while it has a job to
// show, or a start the manager answered was signalled (48.4); a start the
// manager did not answer shows it only when the jobs read finds a job (48.8). A
// poll never signs the page out (48.20, DESIGN.md 3).
import { useCallback, useEffect, useId, useMemo, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type ApiError,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { LLAMA, STRATA } from './engines.ts'
import PrepareDone from './PrepareDone.tsx'
import { fileSize } from './ModelSource.tsx'
import { focusHeading } from './ReadAgain.tsx'
import { modelProfileHref } from './route.ts'
import type { Session } from './session.ts'
import SignIn from './SignIn.tsx'
import { StaleLine, useStaleState } from './StaleState.tsx'
import { t } from './strings.ts'

/** One job of GET /api/downloads, as the bff answers it (api-contract.md). */
export type Job = {
  job: string
  state: string
  name: string
  repo: string
  done: number
  total: number
  profile: string | null
  error: ApiError | null
  /** The engine the job prepares for (`strata` for a Strata prepare, 99.13). */
  engine: string
  /** The step a Strata prepare is in, the manager's own words (99.13). */
  phase: string | null
  /** The Strata configuration the done prepare was added to, `<profile>/<model>` (99.18). */
  shadow: string | null
  /** The llama.cpp model profile a Strata prepare was made from (99b, S8d8a); null otherwise. */
  source: string | null
  /** The name of the configuration `shadow` names, when the bff reports it (107.13). */
  shadowName?: string | null
}

function jobOf(value: unknown): Job | null {
  if (
    !isRecord(value) ||
    typeof value.job !== 'string' ||
    typeof value.state !== 'string'
  )
    return null
  const error =
    isRecord(value.error) && typeof value.error.key === 'string'
      ? {
          key: value.error.key,
          args: Array.isArray(value.error.args)
            ? value.error.args.filter((a): a is string => typeof a === 'string')
            : [],
        }
      : null
  return {
    job: value.job,
    state: value.state,
    name: typeof value.name === 'string' ? value.name : '',
    repo: typeof value.repo === 'string' ? value.repo : '',
    done: typeof value.done === 'number' ? value.done : 0,
    total: typeof value.total === 'number' ? value.total : 0,
    profile: typeof value.profile === 'string' ? value.profile : null,
    error,
    engine: typeof value.engine === 'string' ? value.engine : LLAMA,
    phase: typeof value.phase === 'string' ? value.phase : null,
    shadow: typeof value.shadow === 'string' ? value.shadow : null,
    source: typeof value.source === 'string' ? value.source : null,
    shadowName: typeof value.shadowName === 'string' ? value.shadowName : null,
  }
}

function jobsOf(body: unknown): Job[] {
  if (!isRecord(body) || !Array.isArray(body.jobs)) return []
  return body.jobs.map(jobOf).filter((j): j is Job => j !== null)
}

/** What the panel shows (section B): the last job when it runs, failed or was
 *  cancelled, a done job after this visit saw it running, or a job this visit
 *  saw running that the list no longer carries. `done` and `gone` stay until
 *  the page is left (48.17, 48.18). A start the manager answered shows the
 *  `starting` state at once, until the first read replaces it (brief 50,
 *  50.1). */
type Watch =
  | { kind: 'none' }
  | {
      kind: 'starting'
      job: string
      name: string
      repo: string
      engine?: string
    }
  | { kind: 'job'; job: Job }
  | { kind: 'done'; job: Job }
  | { kind: 'gone'; name: string; engine: string }

/** The start a 202 answered (brief 50, 50.1): the job, the trimmed name and
 *  the repo the create form sent. The signal itself (the list page's) carries
 *  no payload, so the form offers the start here just before it signals, and
 *  the panel reads it at render: the starting state shows in the same commit
 *  that shows the panel, and the read that absorbs it re-renders the panel
 *  through the pool (see the read). */
type Start = { job: string; name: string; repo: string; engine?: string }
let offered: Start | null = null

/** The create form offers the 202's start to the panel. */
export function offerStart(start: Start) {
  offered = start
}

/** The Strata jobs this page load has drawn as a done row (106.11): a done job
 *  not in it is drawn the first time a panel reads it, once per load. Never
 *  written to storage; a reload empties it. Tests empty it with
 *  `resetDrawnDone` between tests. */
const drawnDone = new Set<string>()

/** For tests only (106.13): forgets the done rows this load has drawn. */
export function resetDrawnDone() {
  drawnDone.clear()
}

/** What the reads keep: the jobs seen running (id to name and engine) and the watch. */
type Pool = {
  seen: Record<string, { name: string; engine: string }>
  watch: Watch
}

/** The panel's state: the pool the reads keep and the in-flight action, if
 *  any. One state, so a read's answer clears a Cancelling busy in the same
 *  update that shows the job's new state (DP1): no commit shows Discard while
 *  a busy is set, and a press there is never dropped silently. */
type View = { pool: Pool; busy: 'cancel' | 'discard' | null }

/** The states a job is shown in while it lives on the node. */
const ACTIVE = new Set(['running', 'failed', 'cancelled'])

/** The next pool after a read: pure, so one read answers it in one setState. */
function nextPool(prev: Pool, jobs: Job[]): Pool {
  const seen = { ...prev.seen }
  for (const j of jobs)
    if (j.state === 'running') seen[j.job] = { name: j.name, engine: j.engine }
  const watch = prev.watch
  if (watch.kind === 'done' || watch.kind === 'gone') {
    const running = jobs.find(
      (j) =>
        j.state === 'running' &&
        (watch.kind === 'gone' || j.job !== watch.job.job),
    )
    if (running !== undefined)
      return { seen, watch: { kind: 'job', job: running } }
    return { seen, watch }
  }
  const last = jobs[jobs.length - 1]
  if (last !== undefined && ACTIVE.has(last.state))
    return { seen, watch: { kind: 'job', job: last } }
  if (
    last !== undefined &&
    last.state === 'done' &&
    (last.job in seen ||
      (isPrepare(last) && last.profile !== null && !drawnDone.has(last.job)))
  )
    return { seen, watch: { kind: 'done', job: last } }
  for (const id of Object.keys(seen))
    if (!jobs.some((j) => j.job === id))
      return {
        seen,
        watch: {
          kind: 'gone',
          name: seen[id]?.name ?? '',
          engine: seen[id]?.engine ?? LLAMA,
        },
      }
  return { seen, watch: { kind: 'none' } }
}

/** True when a watch leaves the job shown it was: another job, another state,
 *  or no job at all. The change a Cancel answered 204 waits for before its
 *  Cancelling busy clears (D2). */
function movedWatch(prev: Watch, next: Watch): boolean {
  if (prev.kind !== 'job' || next.kind !== 'job') return true
  return prev.job.job !== next.job.job || prev.job.state !== next.job.state
}

/** The reason a failed job's error key names (48.15, 99.17); none for a key
 *  the page does not map, or no error at all. */
function reasonOf(error: ApiError | null): string | null {
  if (error === null) return null
  switch (error.key) {
    case 'download-failed':
      return error.args[0] ?? ''
    case 'models-dir-not-writable':
      return t('download-error-not-writable')
    case 'download-placed-path-refused':
      return t('download-error-placed', error.args[0] ?? '')
    case 'download-account-unusable':
      return t('download-error-account')
    case 'model-profile-name-taken':
    case 'profile-name-taken':
      return t('download-error-name-taken', error.args[0] ?? '')
    default:
      return null
  }
}

/** The status sentence of a failed job: the reason by the job's error key;
 *  none, the unknown sentence (48.15; a Strata prepare 99.17). */
function failedText(job: Job): string {
  const reason = reasonOf(job.error)
  if (isPrepare(job)) {
    // A key the page does not map shows the manager's own text (99.17).
    const text = reason ?? job.error?.args[0] ?? ''
    return text === ''
      ? t('prepare-failed-unknown', job.name)
      : t('prepare-failed', job.name, text)
  }
  return reason === null
    ? t('download-failed-unknown', job.name)
    : t('download-failed', job.name, reason)
}

/** The engine of the job a watch shows (none for a watch with no job). */
function shownEngine(watch: Watch): string | undefined {
  if (watch.kind === 'starting') return watch.engine
  if (watch.kind === 'job' || watch.kind === 'done') return watch.job.engine
  if (watch.kind === 'gone') return watch.engine
  return undefined
}

/** True when the job is a Strata prepare, which has its own words (brief 99). */
function isPrepare(job: Job): boolean {
  return job.engine === STRATA
}

/** The one status sentence of the panel (designer review D6): the words of the
 *  state shown, switched in a single line that stays mounted across the states. */
function statusTextOf(watch: Watch, pollStopped: boolean): string {
  const strata = shownEngine(watch) === STRATA
  if (watch.kind === 'starting')
    return strata
      ? t('prepare-running', watch.name)
      : t('download-running', watch.name, watch.repo)
  if (watch.kind === 'job') {
    if (watch.job.state === 'running') {
      if (pollStopped) return t('download-poll-stopped')
      return strata
        ? t('prepare-running', watch.job.name)
        : t('download-running', watch.job.name, watch.job.repo)
    }
    if (watch.job.state === 'cancelled')
      return strata
        ? t('prepare-cancelled', watch.job.name)
        : t('download-cancelled', watch.job.name)
    if (watch.job.state === 'failed') return failedText(watch.job)
    return ''
  }
  if (watch.kind === 'done')
    return strata
      ? t('prepare-done', watch.job.name)
      : t('download-done', watch.job.name)
  if (watch.kind === 'gone')
    return strata
      ? t('prepare-gone', watch.name)
      : t('download-gone', watch.name)
  return ''
}

export default function DownloadPanel({
  signal,
  only,
  onRenewed,
  onReread,
  onStatus,
  rereadRows,
  hideDoneOf,
}: {
  /** The download starts the create form signals (brief 48, CM7b): `count` grows
   *  on every one, a confirmed start and one the manager did not answer in time
   *  alike, and the reads and the dismissal follow it; `confirmed` counts the
   *  starts the manager answered, which show the panel and take the focus at
   *  once (48.4); an unsure start reads the jobs at once and shows the panel
   *  only when the read finds a job (48.8). */
  signal: { count: number; confirmed: number }
  /** Shows the jobs of this engine only (the Strata pages, brief 99 section B). */
  only?: 'strata'
  onRenewed: (session: Session) => boolean
  onReread: () => void
  /** The list's status line, for the words of a discard (48.16). */
  onStatus: (text: string) => void
  /** The list's rows and names read again in place, for a job's done (48.17). */
  rereadRows: () => void
  /** A profile whose done row is not drawn: its Strata form was removed. */
  hideDoneOf?: string
}) {
  const uid = useId()
  const headingId = `${uid}-download-heading`
  const statusId = `${uid}-download-status`
  const heading = useRef<HTMLHeadingElement>(null)
  const discard = useRef<HTMLButtonElement>(null)
  const [view, setView] = useState<View>({
    pool: { seen: {}, watch: { kind: 'none' } },
    busy: null,
  })
  const { pool, busy } = view
  /** The start count a discard dismissed the panel at: a later start shows it
   *  again, the same one never does (48.16). */
  const [dismissedAt, setDismissedAt] = useState<number | null>(null)
  /** The job whose copy confirm is open: its Dismiss is hidden meanwhile
   *  (120 FU120.5). */
  const [copyAsking, setCopyAsking] = useState<string | null>(null)
  const [pollStopped, setPollStopped] = useState(false)
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const [asking, setAsking] = useState(false)
  /** Grows at each sign-in of the dialog: the done row's offer reads again (106.14). */
  const [signIns, setSignIns] = useState(0)
  /** The button a refused action's Sign in returns the focus to (48.19). */
  const refused = useRef<HTMLElement | null>(null)
  // The stale-state line (brief 63 SL.10): the last good answer's moment and
  // the line's showing. Every 2xx read of the jobs is a good answer, and so is
  // the start's 202 (the effect on `signal.confirmed` below); a rejection or a
  // status other than 2xx and 401 ages the line, but only while the panel
  // polls, so a done, failed, cancelled or gone job (whose read is a good
  // answer) empties the region and the reads an action makes afterwards do not
  // fill it. A 401 stops the poll with download-poll-stopped, whose words win:
  // the good answer empties the region and the sentence stays (decision 9).
  const { stale, good: goodAnswer, failed: failedRead } = useStaleState()
  // The poll runs: mirrored for the read below, the one callback of the poll
  // and the actions' reads alike.
  const pollingLive = useRef(false)

  /** The in-flight action of the panel, set by its action and cleared by its
   *  answer or by the read that follows it (the read's answer clears it in the
   *  same update that shows the job's new state, DP1). */
  function setBusyState(next: View['busy']) {
    setView((prev) => (prev.busy === next ? prev : { ...prev, busy: next }))
  }

  /** The read of GET /api/downloads (the poll and the actions' read at once):
   *  a failed read keeps the panel as it was, silently (48.20); a 401 stops the
   *  polling and signs nothing out (48.20). */
  const read = useCallback(() => {
    void call('/api/downloads')
      .then((reply) => {
        if (sessionEnded(reply)) {
          setPollStopped(true)
          // The 401's words win over the line (63 SL.10): the region stays,
          // empty, beside download-poll-stopped.
          goodAnswer()
          return
        }
        if (!reply.ok) {
          // A failed read ages the line (63 SL.10) while the panel polls; one
          // that lands after the panel has left the poll changes nothing.
          if (pollingLive.current) failedRead()
          return
        }
        // The good answer (63 SL.10): the moment the state on screen was read.
        goodAnswer()
        // The read answers: the start the 202 showed is absorbed, and the
        // panel shows what the jobs say (brief 50, 50.1). The done/gone watch
        // of an earlier job goes at the same time, so the reads that follow
        // show the new job's state, failed or cancelled included, not only a
        // running one; the new watch object also re-renders the memo below,
        // which reads the mailbox at render and cannot see its clearing.
        const absorbing = offered !== null
        offered = null
        const jobs = jobsOf(reply.body).filter(
          (j) => only === undefined || j.engine === only,
        )
        setView((prev) => {
          const base: Pool =
            absorbing &&
            (prev.pool.watch.kind === 'done' || prev.pool.watch.kind === 'gone')
              ? { ...prev.pool, watch: { kind: 'none' } }
              : prev.pool
          const next = nextPool(base, jobs)
          // The Cancelling busy of a Cancel answered 204 goes with this
          // answer, in this same update (D2, DP1): it clears when the job
          // shown moves (another job, another state, or none) or when the
          // starting watch it was shown under is absorbed, the changes the
          // state's change below used to clear it on. The commit that shows
          // the new state, Discard included, is thus the first that shows it
          // with no busy set, and a press there is never dropped silently.
          const nextBusy =
            prev.busy === 'cancel' &&
            (absorbing || movedWatch(base.watch, next.watch))
              ? null
              : prev.busy
          return { pool: next, busy: nextBusy }
        })
      })
      .catch(() => {
        // A rejection ages the line as a failed status does (63 SL.10), and
        // only while the panel polls.
        if (pollingLive.current) failedRead()
      })
  }, [goodAnswer, failedRead, only])

  // The first read, when the list has loaded (section B).
  useEffect(() => {
    void read()
  }, [read])

  // A start the form signalled (48.4, 48.8), a confirmed one and an unsure one
  // alike: the jobs are read at once.
  useEffect(() => {
    if (signal.count > 0) void read()
  }, [signal, read])

  // The start a 202 offered (brief 50, 50.1): the 202 is the line's good
  // answer (63 SL.10), the moment the starting panel's state was read.
  useEffect(() => {
    if (signal.confirmed > 0) goodAnswer()
  }, [signal.confirmed, goodAnswer])

  const watch = pool.watch
  // The state the panel shows (brief 50, 50.1): the start a 202 offered shows
  // from the confirmed signal on, in the same commit that shows the panel,
  // until a read answers and absorbs it. The memo reads the mailbox at render;
  // the absorption re-renders it through the pool, whose watch the read gives
  // a new object (see the read above), so the starting state cannot outlive
  // the read that answers it even when the jobs leave the watch unchanged.
  const shown = useMemo<Watch>(
    () =>
      signal.confirmed > 0 && offered !== null
        ? { kind: 'starting', ...offered }
        : watch,
    [signal.confirmed, watch],
  )
  // The done row's job, whose copy confirm hides Dismiss while it is shown
  // (120 FU120.5); stable per job, so the offer's effect runs only when the
  // confirm opens or closes.
  const doneJob = shown.kind === 'done' ? shown.job.job : null
  const onCopyAsking = useCallback(
    (open: boolean) => setCopyAsking(open ? doneJob : null),
    [doneJob],
  )
  // A confirmed start shows the panel (48.4); an unsure start shows it only
  // through a job the read found (48.8); a discard hides it until a later start
  // (48.16).
  const visible =
    (signal.confirmed > 0 || shown.kind !== 'none') &&
    (dismissedAt === null || dismissedAt < signal.count)

  // The focus on the heading of the starts that show the panel: every confirmed
  // start, the second one included (48.4), and an unsure start once its read
  // found a job (48.8); a job appearing from a poll never takes the focus.
  const focused = useRef(0)
  useEffect(() => {
    if (visible && signal.count > focused.current) {
      focused.current = signal.count
      heading.current?.focus()
    }
  }, [signal, visible])

  // The state's change under the panel: running (or the start the 202 showed)
  // to cancelled or failed moves the focus to Discard (48.13, brief 50,
  // 50.1); a job this visit saw running turns done, and the list's rows and names are
  // read again in place (48.17). The busy of a Cancel answered 204 does not go
  // here: the read that answers it clears it in the same update that shows the
  // state's change (D2, DP1), so no commit shows Discard while a busy is set.
  // A done Strata row on screen is recorded, so a panel mounting later in this
  // load does not draw the same job again (106.11).
  useEffect(() => {
    if (shown.kind === 'done' && isPrepare(shown.job))
      drawnDone.add(shown.job.job)
  }, [shown])

  const before = useRef(shown)
  useEffect(() => {
    const prev = before.current
    before.current = shown
    if (
      (prev.kind === 'starting' ||
        (prev.kind === 'job' && prev.job.state === 'running')) &&
      shown.kind === 'job' &&
      (shown.job.state === 'cancelled' || shown.job.state === 'failed')
    ) {
      discard.current?.focus()
    } else if (prev.kind !== 'done' && shown.kind === 'done') {
      rereadRows()
    }
  }, [shown, rereadRows])

  // The poll: every 2 s while the job shown runs, or while the panel shows the
  // start a 202 offered (section B, brief 50, 50.1: a read that fails leaves
  // the starting panel to the next poll, never for good), paused while the
  // tab is hidden and read at once when it returns.
  const polling =
    visible &&
    !pollStopped &&
    (shown.kind === 'starting' ||
      (shown.kind === 'job' && shown.job.state === 'running'))
  useEffect(() => {
    if (!polling) return
    const id = window.setInterval(() => {
      if (!document.hidden) void read()
    }, 2000)
    const onVisible = () => {
      if (!document.hidden) void read()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => {
      window.clearInterval(id)
      document.removeEventListener('visibilitychange', onVisible)
    }
  }, [polling, read])

  // The mirror the read's stale-state calls check (63 SL.10).
  useEffect(() => {
    pollingLive.current = polling
  }, [polling])

  /** The answer of a Cancel or a Discard (48.19): the button active again, the
   *  alert in the panel's own place after the buttons, and the jobs read at
   *  once where the answer says the node's state moved or is unknown. */
  function answered(
    button: HTMLElement,
    reply: Reply | undefined,
    name: string,
  ) {
    setBusyState(null)
    if (reply === undefined) {
      setAlert({ text: t('request-failed'), signIn: false })
      void read()
      return
    }
    if (reply.ok) return
    if (reply.status === 404) {
      setAlert({ text: t('download-gone', name), signIn: false })
      void read()
      return
    }
    // A Strata prepare whose partial files are not safe to remove (99.16): the
    // row stays and Discard stays active, so no read follows.
    if (
      reply.status === 422 &&
      isRecord(reply.body) &&
      reply.body.key === 'strata-discard-unsafe'
    ) {
      setAlert({ text: t('api-strata-discard-unsafe'), signIn: false })
      return
    }
    if (reply.status === 409) {
      setAlert({ text: t('api-download-running'), signIn: false })
      void read()
      return
    }
    if (sessionEnded(reply)) {
      refused.current = button
      setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    if (reply.status === 503) {
      setAlert({ text: t('api-client-unavailable'), signIn: false })
      return
    }
    setAlert({ text: t('request-failed'), signIn: false })
    void read()
  }

  /** Cancel (48.13): DELETE with no query; the 204 keeps the button reading
   *  Cancelling until the state changes, and reads the jobs at once. The start
   *  the 202 showed cancels its job the same way (brief 50, 50.1). */
  async function cancel(button: HTMLElement) {
    if (busy !== null) return
    const target =
      shown.kind === 'job' && shown.job.state === 'running'
        ? { job: shown.job.job, name: shown.job.name }
        : shown.kind === 'starting'
          ? { job: shown.job, name: shown.name }
          : null
    if (target === null) return
    setBusyState('cancel')
    const reply = await call(
      `/api/downloads/${encodeURIComponent(target.job)}`,
      {
        method: 'DELETE',
      },
    ).catch(() => undefined)
    if (reply !== undefined && reply.ok) {
      void read()
      return
    }
    answered(button, reply, target.name)
  }

  /** Discard (48.16): DELETE with discard=1; the 204 takes the panel away, says
   *  it on the list's status line and puts the focus on the page heading. */
  async function discardJob(button: HTMLElement) {
    if (busy !== null || shown.kind !== 'job') return
    const { job } = shown
    setBusyState('discard')
    const reply = await call(
      `/api/downloads/${encodeURIComponent(job.job)}?discard=1`,
      { method: 'DELETE' },
    ).catch(() => undefined)
    if (reply !== undefined && reply.ok) {
      setBusyState(null)
      setDismissedAt(signal.count)
      setAlert(null)
      onStatus(
        isPrepare(job)
          ? t('prepare-discarded', job.name)
          : t('download-discarded', job.name),
      )
      focusHeading()
      return
    }
    answered(button, reply, job.name)
  }

  function closeAsking() {
    flushSync(() => setAsking(false))
    refused.current?.focus()
  }

  /** The last control of a done row (107.9, 107.10): the panel goes until a
   *  later start, nothing is sent, and the focus goes to the heading. */
  const dismissButton = (
    <button
      type="button"
      className="secondary"
      onClick={() => {
        setDismissedAt(signal.count)
        focusHeading()
      }}
    >
      {t('download-dismiss')}
    </button>
  )

  /** A sign-in in the dialog: the refused action's button takes the focus back,
   *  and a stopped poll starts again (48.19, 48.20). */
  function signedIn(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setAsking(false)
      setAlert(null)
      setSignIns((n) => n + 1)
    })
    if (pollStopped) {
      setPollStopped(false)
      void read()
    } else if (kept) {
      refused.current?.focus()
    }
    if (!kept) onReread()
  }

  if (!visible || (shown.kind === 'done' && shown.job.profile === hideDoneOf))
    return null
  const running =
    shown.kind === 'job' && shown.job.state === 'running' && !pollStopped
  const strata = shownEngine(shown) === STRATA
  const cancelLabel =
    busy === 'cancel'
      ? strata
        ? t('prepare-cancelling')
        : t('download-cancelling')
      : strata
        ? t('prepare-cancel')
        : t('download-cancel')
  const discardLabel =
    busy === 'discard'
      ? strata
        ? t('prepare-discarding')
        : t('download-discarding')
      : strata
        ? t('prepare-discard')
        : t('download-discard')
  const startingLine = strata
    ? t('prepare-starting-line')
    : t('download-progress-starting')
  return (
    <section className="download-panel" aria-labelledby={headingId}>
      <h2 id={headingId} ref={heading} tabIndex={-1}>
        {shownEngine(shown) === STRATA
          ? t('prepare-panel-title')
          : t('downloads-title')}
      </h2>
      {/* The one status line (designer review D6): it stays mounted across the
          states and only its text switches. */}
      <p role="status" id={statusId}>
        {statusTextOf(shown, pollStopped)}
      </p>
      {/* The start the 202 showed (brief 50, 50.1), before the first read
          answers: the bar indeterminate, the figures line saying it waits. */}
      {shown.kind === 'starting' && (
        <>
          <progress aria-labelledby={statusId} />
          <p>{startingLine}</p>
          <StaleLine since={stale} />
          <button
            type="button"
            className="secondary"
            aria-disabled={busy === 'cancel' || undefined}
            onClick={(e) => void cancel(e.currentTarget)}
          >
            {cancelLabel}
          </button>
        </>
      )}
      {running && (
        <>
          {strata && shown.kind === 'job' && shown.job.phase !== null && (
            <p className="muted">{t('prepare-phase', shown.job.phase)}</p>
          )}
          <progress
            max={shown.job.total}
            aria-labelledby={statusId}
            {...(shown.job.total > 0 ? { value: shown.job.done } : {})}
          />
          {shown.job.total > 0 ? (
            <p>
              {t(
                'download-progress',
                fileSize(shown.job.done),
                fileSize(shown.job.total),
                String(Math.floor((shown.job.done * 100) / shown.job.total)),
              )}
            </p>
          ) : (
            <p>{startingLine}</p>
          )}
          <StaleLine since={stale} />
          <button
            type="button"
            className="secondary"
            aria-disabled={busy === 'cancel' || undefined}
            onClick={(e) => void cancel(e.currentTarget)}
          >
            {cancelLabel}
          </button>
        </>
      )}
      {pollStopped && shown.kind === 'job' && shown.job.state === 'running' && (
        <>
          <progress
            max={shown.job.total}
            aria-labelledby={statusId}
            {...(shown.job.total > 0 ? { value: shown.job.done } : {})}
          />
          {shown.job.total > 0 && (
            <p>
              {t(
                'download-progress',
                fileSize(shown.job.done),
                fileSize(shown.job.total),
                String(Math.floor((shown.job.done * 100) / shown.job.total)),
              )}
            </p>
          )}
          {/* The region stays with the panel, empty: the 401's sentence above
              says what the line would (63 SL.10). */}
          <StaleLine since={stale} />
          <button
            type="button"
            className="secondary"
            onClick={() => setAsking(true)}
          >
            {t('session-sign-in')}
          </button>
        </>
      )}
      {shown.kind === 'job' &&
        (shown.job.state === 'cancelled' || shown.job.state === 'failed') && (
          <>
            {shown.job.state === 'failed' && (
              <p>
                {strata ? t('prepare-failed-next') : t('download-failed-next')}
              </p>
            )}
            <StaleLine since={stale} />
            <button
              type="button"
              className="secondary"
              ref={discard}
              aria-disabled={busy === 'discard' || undefined}
              onClick={(e) => void discardJob(e.currentTarget)}
            >
              {discardLabel}
            </button>
          </>
        )}
      {shown.kind === 'done' && strata && (
        <>
          <PrepareDone
            row={shown.job}
            rereadRows={rereadRows}
            signedIn={signIns}
            onSignIn={() => setAsking(true)}
            onAsking={onCopyAsking}
          />
          <StaleLine since={stale} />
          {copyAsking !== shown.job.job && dismissButton}
        </>
      )}
      {shown.kind === 'done' && !strata && (
        <>
          <p>
            <a href={modelProfileHref(shown.job.profile ?? '')}>
              {t('download-open', shown.job.name)}
            </a>
          </p>
          <StaleLine since={stale} />
          {dismissButton}
        </>
      )}
      {shown.kind === 'gone' && <StaleLine since={stale} />}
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
      {asking && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={signedIn}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </section>
  )
}
