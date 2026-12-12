// The log screen (#/logs/<log>, fe/briefs/71-log-screen.md): part A, the
// route, the heading naming the log, the picker of the node's four logs, the
// instance page's link to its log, and the tail (LG.5 to LG.11: the read's
// states, the box, the lines, the notes and the refusals); part B, the filter
// and Download (LG.13 to LG.20: the field and its count, the Clear, the file
// save and its refusals, the filter note). Follow (part C) joins the toolbar
// in its slice.
import {
  useCallback,
  useDeferredValue,
  useEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import {
  apiError,
  call,
  callFile,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type FileReply,
  type Reply,
} from './api.ts'
import { Icon } from './Icon.tsx'
import {
  instanceName,
  type Answer as InstancesAnswer,
  type Instance,
  type InstancesStore,
} from './Instances.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { logHref } from './route.ts'
import type { SignedOut } from './session.ts'
import { Box, Loading } from './Skeleton.tsx'
import { t } from './strings.ts'

/** One line of the log, as the tail answers it (71 section 0): the UTC time
 * text or null, and the line's text. */
type LogLine = { time: string | null; text: string }

/** The tail's read, answered: the lines, or one of the three refusals that
 * show a Message in place of the tail (71 LG.11). */
type Tail =
  | { kind: 'loaded'; lines: LogLine[]; truncated: boolean }
  | { kind: 'unknown' }
  | { kind: 'unavailable' }
  | { kind: 'failed' }

/** The read's answer, with the two the screen never holds: the session's end
 * (401 and 403 `session-not-administrator`) signs the app out instead (71
 * LG.11, the guide's section 3). */
type TailAnswer = Tail | { kind: 'ended' } | { kind: 'revoked' }

/** A log the screen knows how to name and to read: one of the three fixed
 * names, or `instance/` plus a single id of `[A-Za-z0-9._-]` characters,
 * neither `.` nor `..` (71 LG.1, LV7B review D4). Any other rest of
 * `#/logs/` is no log of this node: the bff is asked nothing about it. */
function knownLog(log: string): boolean {
  if (log === 'manager' || log === 'web' || log === 'gateway') return true
  const id = log.startsWith('instance/') ? log.slice('instance/'.length) : null
  return (
    id !== null && /^[A-Za-z0-9._-]+$/.test(id) && id !== '.' && id !== '..'
  )
}

/** The name of a known log (71 LG.3): the fixed words, or the instance's
 * display name from the nav's list; an id the list does not hold, or the list
 * not read yet, is named `logs-name-instance-unknown`. */
function logName(log: string, instances: Instance[] | null): string {
  switch (log) {
    case 'manager':
      return t('logs-name-manager')
    case 'web':
      return t('logs-name-web')
    case 'gateway':
      return t('logs-name-gateway')
    default: {
      const found = instances?.find(
        (i) => i.id === log.slice('instance/'.length),
      )
      return found === undefined
        ? t('logs-name-instance-unknown')
        : instanceName(found)
    }
  }
}

/** The lines of a 200 body, or null when the body is not the contract's shape
 * (71 section 0): a body that is no object, or whose `lines` is no array of
 * `{time, text}` rows, is a failed read (71 LG.11). */
function tailLines(
  body: unknown,
): { lines: LogLine[]; truncated: boolean } | null {
  if (!isRecord(body) || !Array.isArray(body.lines)) return null
  const lines: LogLine[] = []
  for (const one of body.lines) {
    if (!isRecord(one)) return null
    if (typeof one.text !== 'string') return null
    if (one.time !== null && typeof one.time !== 'string') return null
    lines.push({ time: one.time === null ? null : one.time, text: one.text })
  }
  return { lines, truncated: body.truncated === true }
}

/** Reads one log's tail (71 LG.6): the 15 s limit is `call`'s. A network
 * failure, the time limit, a 502, any other status or key and a malformed
 * body are all the failed read (71 LG.11). */
async function readTail(log: string): Promise<TailAnswer> {
  let reply: Reply
  try {
    reply = await call(`/api/logs/${log}`)
  } catch {
    return { kind: 'failed' }
  }
  if (sessionEnded(reply)) return { kind: 'ended' }
  if (sessionRevoked(reply)) return { kind: 'revoked' }
  if (reply.status === 200) {
    const parsed = tailLines(reply.body)
    return parsed === null
      ? { kind: 'failed' }
      : { kind: 'loaded', lines: parsed.lines, truncated: parsed.truncated }
  }
  const error = apiError(reply.body)
  if (reply.status === 404 && error?.key === 'log-unknown')
    return { kind: 'unknown' }
  if (reply.status === 503 && error?.key === 'log-unavailable')
    return { kind: 'unavailable' }
  return { kind: 'failed' }
}

/** The local time of a line, HH:MM:SS, 24 h (71 LG.8, MDN
 * Intl.DateTimeFormat). */
function lineTime(utc: string): string {
  return new Date(utc).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
    second: '2-digit',
    hourCycle: 'h23',
  })
}

/** The local date in long form, the date row's text (71 LG.9). */
function lineDay(utc: string): string {
  return new Date(utc).toLocaleDateString(undefined, { dateStyle: 'full' })
}

/** The name a downloaded file gets (71 LG.18; LV7B review D1): the filename
 * the reply's Content-Disposition carries, kept as the part after its last
 * / or \; a filename holding control characters, and a part that is empty,
 * `.` or `..`, is no file name, and all of them fall back to the log's
 * route rest with its / as -, plus .log: manager.log, web.log, gateway.log,
 * instance-<id>.log. */
function downloadName(disposition: string | null, log: string): string {
  const fallback = `${log.replace(/\//g, '-')}.log`
  const given = disposition?.match(/filename="([^"]*)"/)?.[1]
  if (given === undefined) return fallback
  if (/\p{Cc}/u.test(given)) return fallback
  const cleaned = given.slice(
    Math.max(given.lastIndexOf('/'), given.lastIndexOf('\\')) + 1,
  )
  return cleaned === '' || cleaned === '.' || cleaned === '..'
    ? fallback
    : cleaned
}

/** The lines oldest first: each a div.log-line of a time cell and the text
 * (71 LG.8), a div.log-day before the first timed line and before each line
 * whose local date differs from the previous timed line's (71 LG.9). A null
 * time keeps its cell empty and never starts a date row. */
function logRows(lines: LogLine[]): ReactNode[] {
  const rows: ReactNode[] = []
  let day: string | null = null
  let n = 0
  for (const line of lines) {
    if (line.time !== null) {
      const today = lineDay(line.time)
      if (today !== day) {
        rows.push(
          <div className="log-day" key={`d${n++}`}>
            {today}
          </div>,
        )
        day = today
      }
    }
    rows.push(
      <div className="log-line" key={`l${n++}`}>
        {line.time === null ? (
          <span />
        ) : (
          <time dateTime={line.time}>{lineTime(line.time)}</time>
        )}
        <span>{line.text}</span>
      </div>,
    )
  }
  return rows
}

export default function LogScreen({
  log,
  store,
  gatewayInstalled,
  filterText,
  onFilterText,
  onSignedOut,
}: {
  /** The route's rest, null for the bare `#/logs`, which is rewritten in
   * place to the first instance of the nav's list, else the manager's log
   * (71 LG.1). */
  log: string | null
  /** The app's one instance list, read and watched as the nav's (71 LG.3,
   * LG.4). */
  store: InstancesStore
  /** The gateway's installed state from the shell's one read (71 LG.4, the
   * rule of 62 GE.1): null while that read is pending, when the picker holds
   * its Gateway link back as the nav's entry does. */
  gatewayInstalled: boolean | null
  /** The filter text, kept by the shell (71 LG.16): the screen is keyed by the
   * address, so a picker change remounts it, and the text has to outlive that
   * remount, which the shell's state does. */
  filterText: string
  /** The filter field typed: the shell keeps the text (71 LG.14). */
  onFilterText: (text: string) => void
  /** Raised when the tail's read answers 401 or 403 (71 LG.11, 09 S1b.1): the
   * app shows the sign-in in place. */
  onSignedOut: (reason: SignedOut) => void
}) {
  // undefined while the list is awaited; the answer or the error key after.
  const [answer, setAnswer] = useState<InstancesAnswer | undefined>(undefined)
  // The log the bare `#/logs` resolves to, once the list answers.
  const [bare, setBare] = useState<string | null>(null)

  // The tail's read state (71 LG.6 to LG.11): null while the read is open,
  // the answer after. A log change shows the new log's pending and never the
  // last log's lines, so the state is adjusted during render, as the picker
  // that follows the saved source does (OptionalPicker, 40 F.4).
  const shownLog = log ?? bare
  const [shown, setShown] = useState<string | null>(null)
  const [tail, setTail] = useState<Tail | null>(null)
  // Whether the read on screen was a Read again: its refusal is an alert, an
  // arrival's a plain paragraph (71 LG.11, fe/DESIGN.md 6).
  const [retried, setRetried] = useState(false)
  // Part B (71 LG.13 to LG.20). The filter text is the shell's (LG.16): the
  // screen is keyed by the address and a picker change remounts it, so the
  // text lives above it and is kept across logs, dropped with the page. The
  // status line and the alert are written by the user's acts alone (LG.15,
  // LG.18, LG.30): the filter's count or the download's done line in the
  // status, a refused download's words in the alert.
  const [status, setStatus] = useState('')
  const [alertText, setAlertText] = useState('')
  // A download in flight (71 LG.18): the button is aria-disabled while it
  // runs, and the ref guards the second press, whose onClick still runs on
  // an aria-disabled button.
  const [downloading, setDownloading] = useState(false)
  const inFlight = useRef(false)
  const fieldRef = useRef<HTMLInputElement>(null)
  if (shown !== shownLog) {
    setShown(shownLog)
    setTail(null)
    setRetried(false)
  }
  // A named log leaves no bare resolution behind (71 LG.1): the bare `#/logs`
  // resolves again each time it is opened, so a past resolution must not flash
  // the old log when the nav's Logs is clicked while a log shows.
  if (log !== null && bare !== null) setBare(null)

  // The shared list, watched as the nav's is (the nav redraws with every
  // answer, and so do the picker's names and the heading's).
  useEffect(() => {
    let live = true
    const unwatch = store.watch((a) => {
      if (live) setAnswer(a)
    })
    void store.read().then((a) => {
      if (live) setAnswer(a)
    })
    return () => {
      live = false
      unwatch()
    }
  }, [store])

  // The bare `#/logs` is rewritten in place, with no history entry (71 LG.1,
  // as 05b 5b.8): the first instance of the nav's order, or the manager's log
  // when the nav holds no instance, the list failed or answered none.
  useEffect(() => {
    if (log !== null) return
    let live = true
    void store.read().then((a) => {
      if (!live) return
      const first = Array.isArray(a) ? a[0] : undefined
      const rest = first === undefined ? 'manager' : `instance/${first.id}`
      history.replaceState(
        null,
        '',
        `${window.location.pathname}${window.location.search}${logHref(rest)}`,
      )
      setBare(rest)
    })
    return () => {
      live = false
    }
  }, [log, store])

  // The arrival focus (fe/DESIGN.md 2.3, 16 17a.1): the page gives its h1 the
  // focus when it opens. The bare #/logs' h1 comes with the list's answer, so
  // the effect follows the log the screen shows, and it moves the focus only
  // while nothing else holds it: a reader who has moved on keeps their place.
  useEffect(() => {
    if (shownLog === null) return
    const heading = document.getElementById('page-heading')
    const active = document.activeElement
    if (
      heading !== null &&
      (active === null || active === document.body || active === heading)
    )
      heading.focus()
  }, [shownLog])

  // The read's number: a read that answers after a newer one started is
  // dropped, so a log picked while a read is open never shows the old log.
  const seq = useRef(0)

  /** The answer on screen: the session's end signs the app out (71 LG.11),
   * the tail's answer replaces the pending. */
  const apply = useCallback(
    (r: TailAnswer) => {
      if (r.kind === 'ended') onSignedOut('ended')
      else if (r.kind === 'revoked') onSignedOut('revoked')
      else setTail(r)
    },
    [onSignedOut],
  )

  // The tail is read at arrival and at every picker change (71 LG.6), once
  // per log; Read again repeats it (71 LG.11).
  useEffect(() => {
    if (shownLog === null || !knownLog(shownLog)) return
    const n = ++seq.current
    void readTail(shownLog).then((r) => {
      if (n === seq.current) apply(r)
    })
  }, [shownLog, apply])

  /** Read again (71 LG.11): the tail is read again, back to the loading
   * state, and the focus lands on the h1 once the answer is on screen, as
   * every Read again does (ReadAgain). */
  const readAgain = (): Promise<void> => {
    if (shownLog === null) return Promise.resolve()
    setTail(null)
    setRetried(true)
    const n = ++seq.current
    return readTail(shownLog).then((r) => {
      if (n !== seq.current) return
      apply(r)
      if (r.kind !== 'ended' && r.kind !== 'revoked') focusHeading()
    })
  }

  // The lines the filter lets through (71 LG.14): the text, lowercased,
  // contains the value, lowercased; the time is not matched. The deferred
  // value keeps the typing smooth over the memoized list (fe/DESIGN.md 5.3).
  const deferredFilter = useDeferredValue(filterText)
  const shownLines = useMemo(() => {
    const lines = tail?.kind === 'loaded' ? tail.lines : []
    const needle = deferredFilter.toLowerCase()
    return needle === ''
      ? lines
      : lines.filter((l) => l.text.toLowerCase().includes(needle))
  }, [tail, deferredFilter])

  /** The status text of a filter (71 LG.15): the count of the lines the text
   * lets through, or the no-match words when none do; nothing while the field
   * is empty. */
  function filterCount(text: string): string {
    if (text === '' || tail === null || tail.kind !== 'loaded') return ''
    const needle = text.toLowerCase()
    const hits = tail.lines.filter((l) =>
      l.text.toLowerCase().includes(needle),
    ).length
    return hits === 0
      ? t('logs-no-match')
      : t('logs-filter-count', String(hits), String(tail.lines.length))
  }

  /** The field typed (71 LG.14, LG.15): the filter takes the text and the
   * count goes to the status, as typed, no Enter, no delay; nothing moves the
   * focus. */
  function typed(text: string): void {
    onFilterText(text)
    setStatus(filterCount(text))
  }

  /** Clear (71 LG.16): the field and the status empty; the Clear button
   * leaves the DOM, so the focus moves back to the field. */
  function clearFilter(): void {
    typed('')
    fieldRef.current?.focus()
  }

  /** Download (71 LG.18, LG.19): one fetch of the download route; a 200 is
   * saved through a temporary anchor on an object URL revoked after the
   * click, and the done line names the file in the status; a refusal says its
   * words in the alert; the session's end signs the app out. The lines on
   * screen are untouched, and the focus stays on the button. */
  async function downloadLog(): Promise<void> {
    if (shownLog === null || tail === null || tail.kind !== 'loaded') return
    if (inFlight.current) return
    const log = shownLog
    inFlight.current = true
    setDownloading(true)
    let reply: FileReply
    try {
      reply = await callFile(`/api/logs/${log}/download`)
    } catch {
      inFlight.current = false
      setDownloading(false)
      setAlertText(t('logs-download-failed'))
      return
    }
    inFlight.current = false
    setDownloading(false)
    if (sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (reply.ok) {
      const name = downloadName(reply.disposition, log)
      const url = URL.createObjectURL(
        new Blob([reply.text], { type: 'text/plain' }),
      )
      const a = document.createElement('a')
      a.href = url
      a.download = name
      a.click()
      // The revoke waits for a later task, queued after the click's own
      // (71 LG.18, LV7B review D2).
      setTimeout(() => URL.revokeObjectURL(url), 0)
      setAlertText('')
      setStatus(t('logs-download-done', name))
      return
    }
    const error = apiError(reply.body)
    if (reply.status === 404 && error?.key === 'log-unknown')
      setAlertText(t('api-log-unknown'))
    else if (reply.status === 503 && error?.key === 'log-unavailable')
      setAlertText(t('api-log-unavailable'))
    else setAlertText(t('logs-download-failed'))
  }

  // The box is scrolled to its end once the answer is on screen (71 LG.7):
  // the newest line in view. Focus stays on the h1; the box is a Tab stop of
  // its own, so the lines scroll by keyboard (2.1.1).
  const boxRef = useRef<HTMLDivElement>(null)
  useEffect(() => {
    const el = boxRef.current
    if (el !== null) el.scrollTop = el.scrollHeight
  }, [tail])

  if (shownLog === null) {
    // The bare route resolves to a log once the list answers (71 LG.1).
    return <Loading text={t('logs-loading')} shape={<Box />} />
  }

  const known = knownLog(shownLog)
  const instances = Array.isArray(answer) ? answer : null
  const title = known
    ? t('logs-title', logName(shownLog, instances))
    : t('nav-logs')

  // The filter field and the Download note exist only over a log with lines
  // (71 LG.13, LG.20): no filter over nothing, and no note over a field that
  // is not there.
  const filterable = tail?.kind === 'loaded' && tail.lines.length > 0
  const filtering = filterable && filterText !== ''

  // The Download button (71 LG.17, LG.18): the toolbar row's last control,
  // its icon aria-hidden, and aria-disabled, never disabled, so the focus
  // stays, while the tail is pending or a download runs. While the filter
  // holds text, the note under the row is its description (LG.20).
  const downloadButton = (
    <button
      type="button"
      className="secondary"
      aria-disabled={tail === null || downloading ? true : undefined}
      aria-describedby={filtering ? 'logs-download-note' : undefined}
      onClick={() => void downloadLog()}
    >
      <Icon name="download" />
      {downloading ? t('logs-download-pending') : t('logs-download')}
    </button>
  )

  return (
    <>
      <PageHeading text={title} />
      <p className="intro">{t('logs-intro')}</p>
      {/* The picker holds back until the instance list and the shell's gateway
          read have both answered (71 LG.4): the row shows all the logs at
          once, and a row that grows entries as the reads land would move
          under the pointer. */}
      {answer !== undefined && gatewayInstalled !== null && (
        <nav className="logs-picker" aria-label={t('logs-picker')}>
          <ul>
            {instances?.map((i) => (
              <li key={i.id}>
                <a
                  className="logs-pick"
                  href={logHref(`instance/${i.id}`)}
                  aria-current={
                    shownLog === `instance/${i.id}` ? 'page' : undefined
                  }
                  // The name is one line with an ellipsis past 16rem (71 LG.4,
                  // as the nav, brief 37): the title holds it whole.
                  title={instanceName(i)}
                >
                  {instanceName(i)}
                </a>
              </li>
            ))}
            {gatewayInstalled && (
              <li>
                <a
                  className="logs-pick"
                  href={logHref('gateway')}
                  aria-current={shownLog === 'gateway' ? 'page' : undefined}
                >
                  {t('logs-name-gateway')}
                </a>
              </li>
            )}
            <li>
              <a
                className="logs-pick"
                href={logHref('manager')}
                aria-current={shownLog === 'manager' ? 'page' : undefined}
              >
                {t('logs-name-manager')}
              </a>
            </li>
            <li>
              <a
                className="logs-pick"
                href={logHref('web')}
                aria-current={shownLog === 'web' ? 'page' : undefined}
              >
                {t('logs-name-web')}
              </a>
            </li>
          </ul>
        </nav>
      )}
      {!known ? (
        // A rest that is no log of this node (71 LG.1): the message in place
        // of the tail, and no request was sent.
        <p>{t('api-log-unknown')}</p>
      ) : tail === null ? (
        // The read is open (71 LG.6): the toolbar's row is there with its
        // Download, aria-disabled until the tail answered (71 LG.17), the
        // loading text is read politely, and 300 ms in the skeleton stands
        // in the box's place.
        <>
          <div className="logs-tools">{downloadButton}</div>
          <p className="logs-status" role="status">
            {status}
          </p>
          {/* The refusal's icon comes with its words, as the field error's
              does (71 review LG.19); an empty alert carries none. */}
          <p className="logs-alert" role="alert">
            {alertText !== '' && <Icon name="circle-alert" />}
            {alertText}
          </p>
          <Loading
            text={t('logs-loading')}
            shape={<span className="logs-skeleton" />}
          />
        </>
      ) : tail.kind === 'loaded' ? (
        <>
          {/* The toolbar's row (71 LG.5): the filter field first (LG.13),
              the Clear button inside its row while the field holds text
              (LG.16), and Download last (LG.17); the Follow switch (part C)
              joins them. The field's hint is the filter's last child (71
              review LG.5, LG71c): below 45em it flows under the input, and
              from 45em the toolbar's grid places it on the row under the
              controls, Download aligned to the field's bottom. The status
              and the alert are always in the DOM, empty until an act writes
              to them. */}
          <div className="logs-tools">
            {filterable && (
              <div className="logs-filter">
                <label htmlFor="logs-filter">{t('logs-filter-label')}</label>
                <div className="logs-filter-row">
                  <Icon name="search" />
                  <input
                    ref={fieldRef}
                    id="logs-filter"
                    type="search"
                    autoComplete="off"
                    spellCheck={false}
                    aria-describedby="logs-filter-hint"
                    value={filterText}
                    onChange={(e) => typed(e.target.value)}
                    onKeyDown={(e) => {
                      if (e.key === 'Escape' && filterText !== '') {
                        e.preventDefault()
                        typed('')
                      }
                    }}
                  />
                  {filterText !== '' && (
                    <button
                      type="button"
                      className="secondary"
                      onClick={clearFilter}
                    >
                      {t('logs-filter-clear')}
                    </button>
                  )}
                </div>
                {/* The field's hint (71 LG.13), the filter's last child, and
                    its id what the field's aria-describedby names (71 review
                    LG.5, LG71c). */}
                <p id="logs-filter-hint" className="logs-filter-hint">
                  {t('logs-filter-hint')}
                </p>
              </div>
            )}
            {downloadButton}
          </div>
          {/* The Download note (71 LG.20): while the filter holds text, the
              Download saves the whole log, and the note sits between the row
              and the status, the button's description. */}
          {filtering && (
            <p className="logs-download-note" id="logs-download-note">
              {t('logs-download-filter-note')}
            </p>
          )}
          <p className="logs-status" role="status">
            {status}
          </p>
          <p className="logs-alert" role="alert">
            {alertText !== '' && <Icon name="circle-alert" />}
            {alertText}
          </p>
          <div
            className="logs-box"
            role="region"
            tabIndex={0}
            aria-label={t('logs-lines', logName(shownLog, instances))}
            ref={boxRef}
          >
            {tail.truncated && (
              <p className="logs-note">{t('logs-truncated')}</p>
            )}
            {tail.lines.length === 0 ? (
              <p className="muted">{t('logs-empty')}</p>
            ) : shownLines.length === 0 ? (
              // No line matches (71 LG.15): the words stand in place of the
              // lines, as the empty log's do, and say it in the status.
              <p className="muted">{t('logs-no-match')}</p>
            ) : (
              logRows(shownLines)
            )}
          </div>
        </>
      ) : (
        // The tail's refusal (71 LG.11, LG.37): the Message in place of the
        // toolbar, its status lines and the box, the picker keeping its
        // place. After Read again it is an alert; at arrival a plain
        // paragraph.
        <>
          <p className="logs-message" role={retried ? 'alert' : undefined}>
            {tail.kind === 'unknown'
              ? t('api-log-unknown')
              : tail.kind === 'unavailable'
                ? t('api-log-unavailable')
                : t('logs-failed')}
          </p>
          {tail.kind !== 'unknown' && <ReadAgain onRead={readAgain} />}
        </>
      )}
    </>
  )
}
