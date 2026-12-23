// The log screen (#/logs/<log>, fe/briefs/71-log-screen.md): part A, the
// route, the heading naming the log, the picker of the node's four logs, the
// instance page's link to its log, and the tail (LG.5 to LG.11: the read's
// states, the box, the lines, the notes and the refusals); part B, the filter
// and Download (LG.13 to LG.20: the field and its count, the Clear, the file
// save and its refusals, the filter note); part C, Follow (LG.21 to LG.33:
// the switch, the stream of logStream.ts, the reader's place, Jump to newest,
// the gap row, the cap, the retry and the hidden tab).
import {
  memo,
  useCallback,
  useDeferredValue,
  useEffect,
  useLayoutEffect,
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
import { followLog, logLines, type LogLine } from './logStream.ts'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { logHref } from './route.ts'
import type { SignedOut } from './session.ts'
import { Box, Loading } from './Skeleton.tsx'
import { t } from './strings.ts'

/** A row the box holds: a line, numbered for its key and with its local date
 * worked out once, or the mark of skipped lines (71 LG.26). */
type Held = { n: number; time: string | null; text: string; day: string | null }
type Item = Held | { n: number; gap: true }

/** The most lines the page holds for one log (71 LG.29). */
const HELD_LINES = 2000

/** How near its end the box counts as being at it (71 LG.24). */
const END_SLACK_PX = 24

const atEnd = (box: HTMLElement): boolean =>
  box.scrollHeight - box.scrollTop - box.clientHeight <= END_SLACK_PX

/** The sizes a scroll position hangs on, null for a box that is not laid
 * out. */
const sizeOf = (box: HTMLElement): string | null =>
  box.clientHeight > 0 ? `${box.scrollHeight} ${box.clientHeight}` : null

/** A stream that ends again this soon after a reopen is lost (71 LG.31). */
const LOST_WITHIN_MS = 30_000
const REOPEN_AFTER_MS = 2_000

/** The last row number given out: the rows' keys stay as lines are dropped. */
let serial = 0

function held(lines: LogLine[]): Held[] {
  return lines.map((l) => ({
    n: serial++,
    time: l.time,
    text: l.text,
    day: l.time === null ? null : lineDay(l.time),
  }))
}

const isLine = (item: Item): item is Held => !('gap' in item)

/** The loaded tail: what the box shows, and the read's cursor. */
type Loaded = {
  kind: 'loaded'
  items: Item[]
  truncated: boolean
  dropped: boolean
  cursor: string | null
}

/** The tail with more rows, the oldest dropped past the cap (71 LG.29). */
function grown(tail: Loaded, more: Item[]): Loaded {
  const items = tail.items.concat(more)
  let over = items.filter(isLine).length - HELD_LINES
  if (over <= 0) return { ...tail, items }
  let cut = 0
  while (over > 0) if (isLine(items[cut++]!)) over--
  return { ...tail, items: items.slice(cut), dropped: true }
}

/** The tail's read, answered: the lines, or one of the three refusals that
 * show a Message in place of the tail (71 LG.11). */
type Tail =
  Loaded | { kind: 'unknown' } | { kind: 'unavailable' } | { kind: 'failed' }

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
    const body = reply.body
    const lines = logLines(body)
    return lines === null || !isRecord(body)
      ? { kind: 'failed' }
      : {
          kind: 'loaded',
          items: held(lines),
          truncated: body.truncated === true,
          dropped: false,
          cursor: typeof body.cursor === 'string' ? body.cursor : null,
        }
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

/** One line (71 LG.8): the time cell and the text. Memoized, so an arriving
 * batch renders its own rows alone. */
const Line = memo(function Line({ line }: { line: Held }) {
  return (
    <div className="log-line">
      {line.time === null ? (
        <span />
      ) : (
        <time dateTime={line.time}>{lineTime(line.time)}</time>
      )}
      <span>{line.text}</span>
    </div>
  )
})

/** The rows oldest first: each line, a div.log-day before the first timed line
 * and before each line whose local date differs from the previous timed line's
 * (71 LG.9), and the gap rows (71 LG.26). A null time never starts a date
 * row. */
function logRows(items: Item[]): ReactNode[] {
  const rows: ReactNode[] = []
  let day: string | null = null
  for (const item of items) {
    if (!isLine(item)) {
      rows.push(
        <div className="log-gap" key={item.n}>
          <Icon name="triangle-alert" />
          {t('logs-gap')}
        </div>,
      )
      continue
    }
    if (item.day !== null && item.day !== day) {
      day = item.day
      rows.push(
        <div className="log-day" key={`d${item.n}`}>
          {day}
        </div>,
      )
    }
    rows.push(<Line line={item} key={item.n} />)
  }
  return rows
}

/** True while the tab is not hidden (71 LG.32). */
function useTabVisible(): boolean {
  const [visible, setVisible] = useState(
    () => document.visibilityState !== 'hidden',
  )
  useEffect(() => {
    const changed = () => setVisible(document.visibilityState !== 'hidden')
    document.addEventListener('visibilitychange', changed)
    return () => document.removeEventListener('visibilitychange', changed)
  }, [])
  return visible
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
  // Part C (71 LG.21 to LG.33). The switch, and the number of the first row
  // that arrived after the reader left the end (LG.24, LG.25).
  const [follow, setFollow] = useState(false)
  const [unseenFrom, setUnseenFrom] = useState<number | null>(null)
  const visible = useTabVisible()
  // The last cursor held (LG.22) and whether the next 200 is the user's to
  // hear of (LG.30).
  const cursorRef = useRef<string | null>(null)
  const announce = useRef(false)
  // Whether the reader is at the end (LG.24): after a tail read, a Jump or a
  // scroll of theirs to the end. While they are, the box goes back to its end
  // whenever it or its rows change size. The sizes last seen tell a scroll of
  // the reader's from one a change of size brought.
  const atEndRef = useRef(true)
  const sizeRef = useRef<string | null>(null)
  // Where the box was last seen or put: a scroll of the reader's whose event
  // has not come yet shows against it.
  const topRef = useRef(0)
  const boxRef = useRef<HTMLDivElement | null>(null)
  if (shown !== shownLog) {
    setShown(shownLog)
    setTail(null)
    setRetried(false)
    setFollow(false)
    setUnseenFrom(null)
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
      else {
        if (r.kind === 'loaded') {
          cursorRef.current = r.cursor
          atEndRef.current = true
          setUnseenFrom(null)
        }
        setTail(r)
      }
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

  /** The box to its end, and where that is noted. */
  const toBottom = useCallback((box: HTMLElement) => {
    box.scrollTop = box.scrollHeight
    topRef.current = box.scrollTop
  }, [])

  // The stream (71 LG.22 to LG.33): open while the switch is On and the tab is
  // shown; the cleanup aborts it, which frees the session's stream slot.
  useEffect(() => {
    if (!follow || !visible || shownLog === null) return
    const log = shownLog
    const stopped = new AbortController()
    const { signal } = stopped
    let wait: ReturnType<typeof setTimeout> | undefined

    /** The switch back to Off, with the reason in the alert (LG.28). */
    const off = (words: string) => {
      setFollow(false)
      setUnseenFrom(null)
      setAlertText(words)
      // The line that says Follow runs is no longer so.
      setStatus((now) => (now === t('logs-follow-started') ? '' : now))
    }
    /** Appends rows, keeping the reader's place (LG.24). */
    const append = (more: Item[]) => {
      const el = boxRef.current
      if (
        el !== null &&
        el.scrollTop < topRef.current &&
        !atEnd(el) &&
        (sizeRef.current === null || sizeRef.current === sizeOf(el))
      )
        atEndRef.current = false
      const first = more[0]
      if (!atEndRef.current && first !== undefined)
        setUnseenFrom((n) => n ?? first.n)
      setTail((now) => (now?.kind === 'loaded' ? grown(now, more) : now))
    }

    async function run(): Promise<void> {
      let badCursor = false
      // When the last lost stream ended, and whether this request reopens one.
      let endedAt: number | null = null
      let reopening = false
      for (;;) {
        const end = await followLog(log, cursorRef.current, signal, {
          open: () => {
            badCursor = false
            reopening = false
            if (announce.current) setStatus(t('logs-follow-started'))
            announce.current = false
          },
          lines: (lines, cursor) => {
            if (cursor !== null) cursorRef.current = cursor
            append(held(lines))
          },
          gap: () => append([{ n: serial++, gap: true }]),
        })
        if (signal.aborted) return
        if (end.kind === 'refused') {
          const { reply } = end
          if (sessionEnded(reply)) return onSignedOut('ended')
          if (sessionRevoked(reply)) return onSignedOut('revoked')
          const key = apiError(reply.body)?.key
          if (reply.status === 400 && key === 'log-bad-cursor') {
            if (badCursor) return off(t('logs-follow-failed'))
            // The journal no longer holds the cursor: the tail anew (LG.27).
            badCursor = true
            const r = await readTail(log)
            if (signal.aborted) return
            if (r.kind !== 'loaded') {
              if (r.kind === 'ended' || r.kind === 'revoked') return apply(r)
              return off(t('logs-follow-failed'))
            }
            apply(r)
            continue
          }
          if (reopening) return off(t('logs-follow-lost'))
          if (reply.status === 429 && key === 'log-streams-full')
            return off(t('api-log-streams-full'))
          if (reply.status === 503 && key === 'log-unavailable')
            return off(t('api-log-unavailable'))
          if (reply.status === 404 && key === 'log-unknown')
            return off(t('api-log-unknown'))
          return off(t('logs-follow-failed'))
        }
        if (end.kind === 'failed')
          return off(t(reopening ? 'logs-follow-lost' : 'logs-follow-failed'))
        if (endedAt !== null && Date.now() - endedAt < LOST_WITHIN_MS)
          return off(t('logs-follow-lost'))
        endedAt = Date.now()
        await new Promise((resolve) => {
          wait = setTimeout(resolve, REOPEN_AFTER_MS)
        })
        if (signal.aborted) return
        reopening = true
      }
    }
    void run()
    return () => {
      stopped.abort()
      clearTimeout(wait)
    }
  }, [follow, visible, shownLog, apply, onSignedOut])

  /** The switch (LG.22, LG.33): inactive until the tail's cursor is held. */
  function toggleFollow(on: boolean): void {
    if (tail?.kind !== 'loaded') return
    announce.current = on
    setFollow(on)
    setUnseenFrom(null)
    setAlertText('')
    setStatus(on ? '' : t('logs-follow-stopped'))
  }

  // However Jump leaves (Follow ended, the box scrolled to its end by hand),
  // a focus on it goes to the box, as on a press (LG.25), not to the body.
  const jumpRef = useCallback(
    (button: HTMLButtonElement) => () => {
      if (document.activeElement === button) boxRef.current?.focus()
    },
    [],
  )

  /** Jump to newest (LG.25): the box to its end, and the focus on it, as the
   * button leaves. */
  function jump(): void {
    const el = boxRef.current
    if (el === null) return
    atEndRef.current = true
    toBottom(el)
    setUnseenFrom(null)
    el.focus()
  }

  // The lines the filter lets through (71 LG.14): the text, lowercased,
  // contains the value, lowercased; the time is not matched. The deferred
  // value keeps the typing smooth over the memoized list (fe/DESIGN.md 5.3).
  const deferredFilter = useDeferredValue(filterText)
  const shownItems = useMemo(() => {
    const items = tail?.kind === 'loaded' ? tail.items : []
    const needle = deferredFilter.toLowerCase()
    return needle === ''
      ? items
      : items.filter((i) => !isLine(i) || i.text.toLowerCase().includes(needle))
  }, [tail, deferredFilter])
  const rows = useMemo(() => logRows(shownItems), [shownItems])
  // Jump's count: the unseen lines the filter, as it is now, lets through.
  const newCount =
    unseenFrom === null
      ? 0
      : shownItems.filter((i) => isLine(i) && i.n >= unseenFrom).length

  /** The status text of a filter (71 LG.15): the count of the lines the text
   * lets through, or the no-match words when none do; nothing while the field
   * is empty. */
  function filterCount(text: string): string {
    if (text === '' || tail === null || tail.kind !== 'loaded') return ''
    const needle = text.toLowerCase()
    const lines = tail.items.filter(isLine)
    const hits = lines.filter((l) =>
      l.text.toLowerCase().includes(needle),
    ).length
    return hits === 0
      ? t('logs-no-match')
      : t('logs-filter-count', String(hits), String(lines.length))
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

  // The box is scrolled to its end once the answer is on screen (71 LG.7),
  // and with arriving rows while the reader is at the end (LG.24), instantly.
  // Focus stays where it is; the box is a Tab stop of its own, so the lines
  // scroll by keyboard (2.1.1).
  useLayoutEffect(() => {
    const el = boxRef.current
    if (el !== null && atEndRef.current) toBottom(el)
  }, [tail, rows, toBottom])
  // The sizes are noted with a new tail alone: a filter's change stays unseen,
  // so the scroll the browser makes for it is not taken for the reader's.
  useLayoutEffect(() => {
    const el = boxRef.current
    if (el !== null) sizeRef.current = sizeOf(el)
  }, [tail])

  // Sizes change without new rows too (a late font, the filter cleared, the
  // window resized): the box and its rows' wrapper are watched.
  const watchBox = useCallback(
    (box: HTMLDivElement) => {
      boxRef.current = box
      const observer =
        typeof ResizeObserver === 'undefined'
          ? null
          : new ResizeObserver(() => {
              if (atEndRef.current) toBottom(box)
              sizeRef.current = sizeOf(box)
            })
      observer?.observe(box)
      if (box.lastElementChild !== null) observer?.observe(box.lastElementChild)
      return () => {
        observer?.disconnect()
        boxRef.current = null
      }
    },
    [toBottom],
  )

  /** A scroll of the reader's says whether they are at the end; one that
   * comes with a changed size is the browser's and says nothing. */
  function scrolled(box: HTMLDivElement): void {
    const seen = sizeRef.current
    sizeRef.current = sizeOf(box)
    topRef.current = box.scrollTop
    if (seen !== null && seen !== sizeRef.current) return
    atEndRef.current = atEnd(box)
    if (atEndRef.current) setUnseenFrom(null)
  }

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
  const filterable = tail?.kind === 'loaded' && tail.items.some(isLine)
  const filtering = filterable && filterText !== ''

  // The Follow switch (71 LG.21): its label, the switch and its word are one
  // item of the toolbar; aria-disabled while there is no tail to follow from.
  const followSwitch = (
    <span className="check">
      <label htmlFor="logs-follow">{t('logs-follow')}</label>
      <input
        type="checkbox"
        role="switch"
        id="logs-follow"
        checked={follow}
        aria-disabled={tail?.kind !== 'loaded' || undefined}
        onChange={(e) => toggleFollow(e.target.checked)}
      />
      <span aria-hidden="true">
        {follow ? t('logs-follow-on') : t('logs-follow-off')}
      </span>
    </span>
  )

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
          <div className="logs-tools">
            {followSwitch}
            {downloadButton}
          </div>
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
              (LG.16), then the Follow switch (LG.21) and Download last
              (LG.17). The field's hint is the filter's last child (71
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
            {followSwitch}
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
            ref={watchBox}
            // Back at the end by the reader, nothing is new (71 LG.24).
            onScroll={(e) => scrolled(e.currentTarget)}
          >
            {tail.truncated && (
              <p className="logs-note">{t('logs-truncated')}</p>
            )}
            {tail.dropped && <p className="logs-note">{t('logs-dropped')}</p>}
            {/* The rows' own wrapper, whose height is watched. */}
            <div>
              {tail.items.length === 0 ? (
                <p className="muted">{t('logs-empty')}</p>
              ) : deferredFilter !== '' && !shownItems.some(isLine) ? (
                // No line matches (71 LG.15): the words stand in place of the
                // lines, as the empty log's do, and say it in the status.
                <p className="muted">{t('logs-no-match')}</p>
              ) : (
                rows
              )}
            </div>
          </div>
          {/* Jump to newest (71 LG.25): after the box, while lines arrived out
              of view. */}
          {follow && newCount > 0 && (
            <button
              ref={jumpRef}
              type="button"
              className="secondary"
              onClick={jump}
            >
              <Icon name="arrow-down" />
              {t('logs-jump')}
              <span>{t('logs-jump-count', String(newCount))}</span>
            </button>
          )}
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
