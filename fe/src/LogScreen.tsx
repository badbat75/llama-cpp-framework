// A log's window (#/logs/<log>, fe/briefs/71-log-screen.md as
// fe/briefs/129-log-window.md amends it): the bar (name, filter, Follow,
// Download), the lines of the tail and of the stream of logStream.ts, the
// filter, the download, the reader's place and the cap, and what Follow does
// about a lost stream, a refused one and a session that ended.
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
import { flushSync } from 'react-dom'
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
import { HintBox, HintTip, useHint } from './Hint.tsx'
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
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { Loading } from './Skeleton.tsx'
import { t } from './strings.ts'

/** A row the box holds: a line, numbered for its key and with its local date
 * worked out once, or the mark of skipped lines (71 LG.26). */
type Held = { n: number; time: string | null; text: string; day: string | null }
type Item = Held | { n: number; gap: true }

/** The most lines the page holds for one log (71 LG.29), and the most while
 * the reader is away from the end (129 LW129.20). */
const HELD_LINES = 2000
const HELD_LINES_AWAY = 10_000

/** How near its end a scroll of the reader's turns Follow on again, and how
 * far from it the box still counts as at it: positions are fractional (129
 * LW129.18). */
const CATCH_END_PX = 24
const AT_END_PX = 1

const fromEnd = (box: HTMLElement): number =>
  box.scrollHeight - box.scrollTop - box.clientHeight

/** The sizes a scroll position hangs on, null for a box that is not laid
 * out. */
const sizeOf = (box: HTMLElement): string | null =>
  box.clientHeight > 0 ? `${box.scrollHeight} ${box.clientHeight}` : null

/** The waits between tries (129 LW129.21, .22, .25): the first, the longest,
 * the one after `log-streams-full`, and how long a stream stays open before
 * the next wait is the first again. */
const RETRY_MS = 2_000
const RETRY_MAX_MS = 30_000
const FULL_RETRY_MS = 30_000
const SETTLED_MS = 30_000
/** How often a followed window reads the tail again, so the session lives
 * (129 LW129.31). */
const KEEP_ALIVE_MS = 5 * 60_000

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

/** The tail with more rows, the oldest lines dropped past `cap` (71 LG.29);
 * a gap row is not counted. */
function grown(tail: Loaded, more: Item[], cap: number): Loaded {
  const items = tail.items.concat(more)
  let over = items.filter(isLine).length - cap
  // Nothing to add or drop: the same tail, so no render.
  if (more.length === 0 && over <= 0) return tail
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

/** The local time a stream was lost, HH:MM, 24 h (129 LW129.23). */
function lostTime(at: number): string {
  return new Date(at).toLocaleTimeString(undefined, {
    hour: '2-digit',
    minute: '2-digit',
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

export default function LogScreen({
  log,
  store,
  onSignedOut,
  onRenewed,
}: {
  /** The route's rest, e.g. `manager` or `instance/<id>`. */
  log: string
  /** The app's one instance list, read for an instance's name (71 LG.3). */
  store: InstancesStore
  /** Raised when the tail's read answers 401 or 403 (71 LG.11, 09 S1b.1): the
   * app shows the sign-in in place. */
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the window's dialog (129 LW129.29). */
  onRenewed: (session: Session) => boolean
}) {
  const known = knownLog(log)
  const [answer, setAnswer] = useState<InstancesAnswer | undefined>(undefined)
  // The tail's read state (71 LG.6 to LG.11): null while the read is open,
  // the answer after.
  const [tail, setTail] = useState<Tail | null>(null)
  // Whether the read on screen was a Read again: its refusal is an alert, an
  // arrival's a plain paragraph (71 LG.11, fe/DESIGN.md 6).
  const [retried, setRetried] = useState(false)
  // The filter text lives as long as the window's page (129 LW129.13). The
  // status line and the alert are written by the user's acts and by coming
  // back (129 LW129.15); the strip says the connection's state.
  const [filterText, setFilterText] = useState('')
  const [status, setStatus] = useState('')
  const [alertText, setAlertText] = useState('')
  const [note, setNote] = useState('')
  // The session ended under the lines on screen (129 LW129.28).
  const [sessionLost, setSessionLost] = useState(false)
  // A download in flight (71 LG.18): the button is aria-disabled while it
  // runs, and the ref guards the second press, whose onClick still runs on
  // an aria-disabled button.
  const [downloading, setDownloading] = useState(false)
  const inFlight = useRef(false)
  const fieldRef = useRef<HTMLInputElement>(null)
  // Follow (129 LW129.17, On at arrival): `follow` wants the stream, `paused`
  // is the reader's scroll up, which keeps it open (LW129.18). The switch shows
  // On with the first and without the second. `unseenFrom` numbers the first
  // row that arrived while paused (LG.24, LG.25).
  const [follow, setFollow] = useState(true)
  const [paused, setPaused] = useState(false)
  const [unseenFrom, setUnseenFrom] = useState<number | null>(null)
  // The last cursor held (LG.22) and whether the next 200 is the user's to
  // hear of (LG.30).
  const cursorRef = useRef<string | null>(null)
  const announce = useRef(false)
  // What the running stream can be told from outside (LW129.28).
  const streamRef = useRef<{ lose: () => void; wake: () => void } | null>(null)
  // When this window last read the tail (LW129.31).
  const readAt = useRef(0)
  // Whether the switch shows On, known before the render that shows it. While
  // it does, the box goes back to its end whenever it or its rows change size.
  // The sizes last seen tell a scroll of the reader's from one a change of
  // size brought.
  const atEndRef = useRef(true)
  const sizeRef = useRef<string | null>(null)
  // Where the box was last seen or put: a scroll of the reader's whose event
  // has not come yet shows against it.
  const topRef = useRef(0)
  // How far from the end the last scroll event found the box.
  const leftRef = useRef(0)
  const boxRef = useRef<HTMLDivElement | null>(null)
  const signIn = useSignInDialog('session-sign-in')

  // An instance's name is the nav list's (71 LG.3).
  const isInstance = known && log.startsWith('instance/')
  useEffect(() => {
    if (!isInstance) return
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
  }, [store, isInstance])

  // The arrival focus (fe/DESIGN.md 2.3, 16 17a.1): the page gives its h1 the
  // focus when it opens, only while nothing else holds it.
  useEffect(() => {
    const heading = document.getElementById('page-heading')
    const active = document.activeElement
    if (
      heading !== null &&
      (active === null || active === document.body || active === heading)
    )
      heading.focus()
  }, [])

  // The read's number: a read that answers after a newer one started is
  // dropped.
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
          setPaused(false)
          setUnseenFrom(null)
          setStatus((now) => (now === t('logs-follow-paused') ? '' : now))
        }
        setTail(r)
      }
    },
    [onSignedOut],
  )

  // The tail is read at arrival (71 LG.6); Read again repeats it (71 LG.11).
  useEffect(() => {
    if (!known) return
    const n = ++seq.current
    readAt.current = Date.now()
    void readTail(log).then((r) => {
      if (n === seq.current) apply(r)
    })
  }, [log, known, apply])

  /** Read again (71 LG.11): the tail is read again, back to the loading
   * state, and the focus lands on the h1 once the answer is on screen, as
   * every Read again does (ReadAgain). */
  const readAgain = (): Promise<void> => {
    setTail(null)
    setRetried(true)
    const n = ++seq.current
    readAt.current = Date.now()
    return readTail(log).then((r) => {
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

  /** The reader scrolled up (LW129.18a): Follow shows Off, the view stays. */
  const pause = useCallback(() => {
    atEndRef.current = false
    announce.current = false
    setPaused(true)
    setStatus(t('logs-follow-paused'))
  }, [])

  // The stream (71 LG.22 to LG.33, 129 LW129.17 to .32): one loop while the
  // switch is On and the tail is held, hidden or not; the cleanup aborts it,
  // which frees the session's stream slot.
  const loaded = tail?.kind === 'loaded'
  useEffect(() => {
    if (!follow || !loaded) return
    const stopped = new AbortController()
    const { signal } = stopped
    let attempt: AbortController | null = null
    let resume: (() => void) | null = null
    let timer: ReturnType<typeof setTimeout> | undefined
    // A session that ended waits for a sign-in, not for a time.
    let lost = false
    // Whether the strip says something, which an open then ends out loud.
    let said = false
    let openedAt: number | null = null
    let downAt: number | null = null
    let delay = RETRY_MS
    let badCursor = false
    let reading = false

    const wake = () => resume?.()
    const lose = () => {
      lost = true
      said = true
      setNote('')
      setSessionLost(true)
    }
    streamRef.current = {
      lose: () => {
        lose()
        attempt?.abort()
        wake()
      },
      wake,
    }

    /** Waits `ms`, or for ever, or until woken. */
    const wait = (ms: number | null) =>
      new Promise<void>((done) => {
        resume = () => {
          clearTimeout(timer)
          resume = null
          done()
        }
        if (ms !== null) timer = setTimeout(resume, ms)
      })

    const online = () => {
      if (!lost) wake()
    }
    const focused = () => {
      if (lost) wake()
    }
    const shown = () => {
      if (document.visibilityState === 'visible') wake()
    }
    window.addEventListener('online', online)
    window.addEventListener('focus', focused)
    document.addEventListener('visibilitychange', shown)

    /** A final answer (LW129.26): the switch Off, the reason in the alert. */
    const off = (words: string) => {
      atEndRef.current = false
      setFollow(false)
      setPaused(false)
      setUnseenFrom(null)
      setNote('')
      setAlertText(words)
      // The line that says Follow runs is no longer so.
      setStatus((now) =>
        now === t('logs-follow-started') || now === t('logs-follow-paused')
          ? ''
          : now,
      )
    }
    /** Appends rows, keeping the reader's place (LG.24). */
    const append = (more: Item[]) => {
      const el = boxRef.current
      if (
        el !== null &&
        atEndRef.current &&
        fromEnd(el) > AT_END_PX &&
        (sizeRef.current === null || sizeRef.current === sizeOf(el))
      )
        pause()
      const first = more[0]
      if (!atEndRef.current && first !== undefined)
        setUnseenFrom((n) => n ?? first.n)
      const cap = atEndRef.current ? HELD_LINES : HELD_LINES_AWAY
      setTail((now) => (now?.kind === 'loaded' ? grown(now, more, cap) : now))
    }
    /** A followed window keeps its session (LW129.31): a chunk, 5 minutes
     * after the last tail read, sends one more and drops its lines. */
    const keepAlive = () => {
      if (reading || Date.now() - readAt.current < KEEP_ALIVE_MS) return
      reading = true
      readAt.current = Date.now()
      call(`/api/logs/${log}`)
        .then((reply) => {
          if (!signal.aborted && sessionRevoked(reply)) onSignedOut('revoked')
        })
        .catch(() => undefined)
        .finally(() => {
          reading = false
        })
    }

    async function run(): Promise<void> {
      for (;;) {
        attempt = new AbortController()
        openedAt = null
        const end = await followLog(log, cursorRef.current, attempt.signal, {
          open: () => {
            badCursor = false
            lost = false
            downAt = null
            openedAt = Date.now()
            if (announce.current) setStatus(t('logs-follow-started'))
            else if (said) setStatus(t('logs-reconnected'))
            announce.current = false
            said = false
            setNote('')
            setSessionLost(false)
          },
          lines: (lines, cursor) => {
            if (cursor !== null) cursorRef.current = cursor
            append(held(lines))
          },
          gap: () => append([{ n: serial++, gap: true }]),
          chunk: keepAlive,
        })
        if (signal.aborted) return
        if (lost && attempt.signal.aborted) {
          await wait(null)
          if (signal.aborted) return
          continue
        }
        let full = false
        let words: string | null = null
        if (end.kind === 'refused') {
          const { reply } = end
          if (sessionEnded(reply)) {
            lose()
            await wait(null)
            if (signal.aborted) return
            continue
          }
          if (sessionRevoked(reply)) return onSignedOut('revoked')
          const key = apiError(reply.body)?.key
          if (reply.status === 404 && key === 'log-unknown')
            return off(t('api-log-unknown'))
          if (reply.status === 400 && key === 'log-bad-cursor' && !badCursor) {
            // The journal no longer holds the cursor: the tail anew (LG.27).
            badCursor = true
            readAt.current = Date.now()
            const r = await readTail(log)
            if (signal.aborted) return
            if (r.kind === 'revoked') return apply(r)
            if (r.kind === 'loaded') {
              apply(r)
              continue
            }
          }
          full = reply.status === 429 && key === 'log-streams-full'
          if (full) words = t('api-log-streams-full')
          else if (reply.status === 503 && key === 'log-unavailable')
            words = t('api-log-unavailable')
        }
        badCursor = false
        lost = false
        if (openedAt !== null && Date.now() - openedAt >= SETTLED_MS)
          delay = RETRY_MS
        downAt ??= Date.now()
        // A stream that was open and ended is tried again with nothing said.
        if (end.kind !== 'ended') {
          said = true
          setSessionLost(false)
          setNote(words ?? t('logs-reconnecting', lostTime(downAt)))
        }
        await wait(full ? FULL_RETRY_MS : delay)
        if (signal.aborted) return
        if (!full) delay = Math.min(delay * 2, RETRY_MAX_MS)
      }
    }
    void run()
    return () => {
      stopped.abort()
      attempt?.abort()
      clearTimeout(timer)
      streamRef.current = null
      window.removeEventListener('online', online)
      window.removeEventListener('focus', focused)
      document.removeEventListener('visibilitychange', shown)
    }
  }, [follow, loaded, log, apply, pause, onSignedOut])

  /** The switch (LG.22, LG.33): inactive until the tail's cursor is held. */
  function toggleFollow(on: boolean): void {
    if (tail?.kind !== 'loaded') return
    setAlertText('')
    if (on && paused) return resume()
    announce.current = on
    setFollow(on)
    setNote('')
    setStatus(on ? '' : t('logs-follow-stopped'))
    if (on) goToEnd()
    else atEndRef.current = false
  }

  /** The sign-in of the window's dialog (LW129.29): on from where it was, the
   * focus on the lines. */
  function signedInAgain(session: Session): void {
    flushSync(() => {
      onRenewed(session)
      setSessionLost(false)
    })
    signIn.close()
    boxRef.current?.focus()
    streamRef.current?.wake()
  }

  // However Jump leaves (Follow ended, the box scrolled to its end by hand),
  // a focus on it goes to the box, as on a press (LG.25), not to the body.
  const jumpRef = useCallback(
    (button: HTMLButtonElement) => () => {
      if (document.activeElement === button) boxRef.current?.focus()
    },
    [],
  )

  /** The box to its end at once: nothing is new, and the lines held past the
   * cap while the reader was away go (LW129.20). */
  function goToEnd(): void {
    atEndRef.current = true
    setPaused(false)
    setUnseenFrom(null)
    setTail((now) =>
      now?.kind === 'loaded' ? grown(now, [], HELD_LINES) : now,
    )
    if (boxRef.current !== null) toBottom(boxRef.current)
  }

  /** Follow on again after the reader's scroll up, the stream still the same
   * one (LW129.18c to e). */
  function resume(): void {
    goToEnd()
    setStatus(t('logs-follow-started'))
  }

  /** Jump to newest (LG.25): Follow on again, and the focus on the box, as
   * the button leaves. */
  function jump(): void {
    resume()
    boxRef.current?.focus()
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
    setFilterText(text)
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
    if (tail === null || tail.kind !== 'loaded') return
    if (inFlight.current) return
    inFlight.current = true
    setDownloading(true)
    setAlertText('')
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
      // The lines stay (LW129.28): only the sign-in is asked for.
      if (streamRef.current === null) setSessionLost(true)
      else streamRef.current.lose()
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

  /** A scroll of the reader's turns Follow off when it leaves the end, and on
   * again when it goes towards the end and stops near it (LW129.18). One that
   * comes with a changed size is the browser's: the box stays followed. */
  function scrolled(box: HTMLDivElement): void {
    const seen = sizeRef.current
    // Both: scroll anchoring moves the box down without bringing it nearer.
    const nearer =
      box.scrollTop > topRef.current && fromEnd(box) < leftRef.current
    leftRef.current = fromEnd(box)
    sizeRef.current = sizeOf(box)
    topRef.current = box.scrollTop
    if (seen !== null && seen !== sizeRef.current) {
      if (atEndRef.current) toBottom(box)
    } else if (atEndRef.current) {
      if (fromEnd(box) > AT_END_PX) pause()
    } else if (paused && nearer && fromEnd(box) <= CATCH_END_PX) resume()
  }

  const instances = Array.isArray(answer) ? answer : null
  const name = known ? logName(log, instances) : ''
  const title = known ? t('logs-title', name) : t('logs-window-unknown')

  // The filter exists only over a log with lines (71 LG.13): no filter over
  // nothing. While it holds text the Download says it saves the whole log.
  const filterable = tail?.kind === 'loaded' && tail.items.some(isLine)
  const filtering = filterable && filterText !== ''
  const downloadBox = useRef<HTMLSpanElement>(null)
  const tipRef = useRef<HTMLSpanElement>(null)
  const hint = useHint(filtering, downloadBox)

  // A log that is not one of this node's, or that the tail says is not kept
  // (LW129.10).
  if (!known || tail?.kind === 'unknown')
    return (
      <>
        <div className="logs-bar">
          <PageHeading text={title} title={title} />
        </div>
        <p className="logs-message">{t('api-log-unknown')}</p>
        <p>
          <a href="#/">{t('not-found-home')}</a>
        </p>
      </>
    )

  const strip = sessionLost ? t('logs-session-ended') : note
  // The tail's read is open or answered with lines: the bar has its controls.
  const usable = tail === null || tail.kind === 'loaded'

  return (
    <>
      <div className="logs-bar">
        <PageHeading text={title} title={title} />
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
                  <Icon name="x" />
                  <span className="visually-hidden">
                    {t('logs-filter-clear')}
                  </span>
                </button>
              )}
            </div>
          </div>
        )}
        {filtering && (
          <span className="logs-count" aria-hidden="true">
            {t(
              'logs-count',
              String(shownItems.filter(isLine).length),
              String(tail.items.filter(isLine).length),
            )}
          </span>
        )}
        {usable && (
          <>
            {/* The switch with its label and word (71 LG.21); aria-disabled
                while there is no tail to follow from. */}
            <span className="check">
              <label htmlFor="logs-follow">{t('logs-follow')}</label>
              <input
                type="checkbox"
                role="switch"
                id="logs-follow"
                checked={follow && !paused}
                aria-disabled={!loaded || undefined}
                onChange={(e) => toggleFollow(e.target.checked)}
              />
              <span aria-hidden="true">
                {follow && !paused ? t('logs-follow-on') : t('logs-follow-off')}
              </span>
            </span>
            {/* aria-disabled, never disabled, so the focus stays (71 LG.17,
                LG.18). */}
            <HintBox boxRef={downloadBox} tipRef={tipRef} hint={hint}>
              <button
                type="button"
                className="secondary"
                aria-disabled={tail === null || downloading ? true : undefined}
                aria-describedby={
                  filtering ? 'logs-download-filter-note' : undefined
                }
                onClick={() => void downloadLog()}
              >
                <Icon name="download" />
                {downloading ? t('logs-download-pending') : t('logs-download')}
              </button>
              {filtering && (
                <HintTip
                  id="logs-download-filter-note"
                  hidden={!hint.shown}
                  tipRef={tipRef}
                  anchorRef={downloadBox}
                  reason={t('logs-download-filter-note')}
                />
              )}
            </HintBox>
          </>
        )}
      </div>
      {usable && (
        <>
          <p className="logs-status visually-hidden" role="status">
            {status}
          </p>
          <div className="logs-strip">
            <span role="status">
              {strip !== '' && (
                <>
                  <Icon name="triangle-alert" />
                  {strip}
                </>
              )}
            </span>
            {sessionLost && (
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
          {/* The refusal's icon comes with its words (71 review LG.19). */}
          <p className="logs-alert" role="alert">
            {alertText !== '' && <Icon name="circle-alert" />}
            {alertText}
          </p>
        </>
      )}
      {tail === null ? (
        // The read is open (71 LG.6): the loading text is read politely, and
        // 300 ms in the skeleton stands in the box's place.
        <Loading
          text={t('logs-loading')}
          shape={<span className="logs-skeleton" />}
        />
      ) : tail.kind === 'loaded' ? (
        <>
          <div
            className="logs-box"
            role="region"
            tabIndex={0}
            aria-label={t('logs-lines', name)}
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
          {newCount > 0 && (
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
        // box. After Read again it is an alert; at arrival a plain paragraph.
        <>
          <p className="logs-message" role={retried ? 'alert' : undefined}>
            {tail.kind === 'unavailable'
              ? t('api-log-unavailable')
              : t('logs-failed')}
          </p>
          <ReadAgain onRead={readAgain} />
        </>
      )}
      {signIn.asking && (
        <SignInDialog
          onSignedIn={signedInAgain}
          onClose={() => signIn.close()}
        />
      )}
    </>
  )
}
