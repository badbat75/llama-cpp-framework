// The bar, strip, timer and session's end of a window of its own that reads at
// a pace (fe/briefs/130-node-live-charts.md, NC130.10 to .13): a metric's
// window and the speed history's (brief 136 LT136.24, .25).
import { useCallback, useEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { Icon } from './Icon.tsx'
import PageHeading from './PageHeading.tsx'
import { focusHeading } from './ReadAgain.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** The longest wait before a failed timer read is tried again (NC130.12). */
const RETRY_S = 30

/** What a read was: every chart read, some, none, or the session's end. */
export type Verdict = 'ok' | 'part' | 'none' | 'ended' | 'revoked'

export type LiveView<T> =
  | { kind: 'loading'; n: number; held: T | null }
  | { kind: 'read'; data: T; alert: boolean }

export type Ends = {
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the window's dialog (NC130.13). */
  onRenewed: (session: Session) => boolean
}

/** Takes the focus to the h1 on arrival, only while nothing else holds it
 * (NC130.3). */
export function useArrivalFocus(ready: boolean) {
  useEffect(() => {
    const active = document.activeElement
    if (ready && (active === null || active === document.body)) focusHeading()
  }, [ready])
}

/** A moment as the Updated line writes it (MT.12). */
function clock(ms: number): string {
  return new Date(ms).toLocaleTimeString(undefined, { timeStyle: 'medium' })
}

/** The reads of a window: at arrival, after the user's act, and by the timer
 * `step` seconds after the last answer. `read` and `judge` keep their
 * identity. */
export function useLiveWindow<T>({
  read: ask,
  judge,
  step,
  onSignedOut,
  onRenewed,
}: Ends & {
  read: (poll: boolean) => Promise<T>
  judge: (data: T) => Verdict
  step: number
}) {
  const [view, setView] = useState<LiveView<T>>({
    kind: 'loading',
    n: 0,
    held: null,
  })
  const [live, setLive] = useState(true)
  const [visible, setVisible] = useState(
    () => document.visibilityState !== 'hidden',
  )
  // When the last read answered, well or not, and the last good one did.
  const [answeredAt, setAnsweredAt] = useState<number | null>(null)
  const [goodAt, setGoodAt] = useState<number | null>(null)
  const [lost, setLost] = useState(false)
  const [ended, setEnded] = useState(false)
  const [paused, setPaused] = useState(false)
  const signIn = useSignInDialog('session-sign-in')

  // The read's number (a late answer is dropped), and the one in flight.
  const seq = useRef(0)
  const busy = useRef<number | null>(null)
  const liveRef = useRef(true)
  // The answer of the charts on screen, or behind the skeleton.
  const held = useRef<T | null>(null)

  /** One read; null when a newer one started before it answered. */
  const read = useCallback(
    async (poll: boolean): Promise<{ data: T } | null> => {
      const n = ++seq.current
      busy.current = n
      const data = await ask(poll)
      if (n !== seq.current) return null
      busy.current = null
      return { data }
    },
    [ask],
  )

  const show = useCallback(
    (data: T, alert: boolean) => {
      const charts = judge(data) !== 'none'
      held.current = charts ? data : null
      setView({ kind: 'read', data, alert })
      if (charts) {
        setGoodAt(Date.now())
        setEnded(false)
      }
      setLost(false)
    },
    [judge],
  )

  /** A read at arrival or after the user's act, over the skeleton. */
  const load = useCallback(
    (alert: boolean): Promise<void> =>
      read(false).then((got) => {
        if (got === null) return
        setAnsweredAt(Date.now())
        const verdict = judge(got.data)
        if (verdict === 'revoked') onSignedOut('revoked')
        else if (verdict === 'ended') {
          // Charts held are kept; with none there is only the sign-in page.
          if (held.current === null) return onSignedOut('ended')
          setEnded(true)
          setView({ kind: 'read', data: held.current, alert: false })
        } else show(got.data, alert)
      }),
    [read, judge, show, onSignedOut],
  )

  /** A read that changes the charts in place, one at a time. `timed` is the
   * timer's, dropped when the switch went Off meanwhile. */
  const refresh = useCallback(
    async (poll: boolean, timed: boolean): Promise<void> => {
      if (busy.current !== null) return
      const got = await read(poll)
      if (got === null || (timed && !liveRef.current)) return
      setAnsweredAt(Date.now())
      const verdict = judge(got.data)
      if (verdict === 'revoked') onSignedOut('revoked')
      else if (verdict === 'ended') setEnded(true)
      else if (verdict === 'ok') show(got.data, false)
      else setLost(true)
    },
    [read, judge, show, onSignedOut],
  )

  useEffect(() => {
    void load(false)
  }, [load])

  // The timer (NC130.10, .12): only over charts that were all read, `step`
  // after the last answer. `due` is that moment, null while none is wanted.
  const steady = view.kind === 'read' && judge(view.data) === 'ok'
  const due =
    !live || ended || !steady || answeredAt === null
      ? null
      : answeredAt + (lost ? Math.min(RETRY_S, step) : step) * 1000
  useEffect(() => {
    if (!visible || due === null) return
    const timer = setTimeout(
      () => void refresh(true, true),
      Math.max(0, due - Date.now()),
    )
    return () => clearTimeout(timer)
  }, [visible, due, refresh])

  useEffect(() => {
    // Back to the window: one read at once if a step has passed, and one try
    // for a session that ended.
    const seen = () => {
      const now = document.visibilityState !== 'hidden'
      setVisible(now)
      if (now && (ended || (due !== null && due <= Date.now())))
        void refresh(true, !ended)
    }
    const focused = () => {
      if (ended) void refresh(true, false)
    }
    document.addEventListener('visibilitychange', seen)
    window.addEventListener('focus', focused)
    return () => {
      document.removeEventListener('visibilitychange', seen)
      window.removeEventListener('focus', focused)
    }
  }, [ended, due, refresh])

  /** A read over the skeleton. */
  function again(alert: boolean): Promise<void> {
    setView({ kind: 'loading', n: seq.current + 1, held: held.current })
    setLost(false)
    return load(alert)
  }

  function toggle(on: boolean) {
    liveRef.current = on
    setLive(on)
    setPaused(false)
    if (on && steady) void refresh(true, false)
  }

  /** The Figures' rows would move under the reader (NC130.11). */
  function figures() {
    if (!liveRef.current) return
    liveRef.current = false
    setLive(false)
    setPaused(true)
  }

  function signedInAgain(session: Session) {
    flushSync(() => {
      onRenewed(session)
      setEnded(false)
    })
    signIn.close()
    focusHeading()
    void refresh(false, false)
  }

  /** The bar (name, ranges, Updated, Live updates), the pause's words and the
   * strip (NC130.5, .12, .13). */
  function bar(title: string, ranges: ReactNode) {
    const strip = ended
      ? t('metric-session-ended')
      : lost && goodAt !== null
        ? t('metric-lost', clock(goodAt))
        : ''
    return (
      <>
        <div className="logs-bar metric-bar">
          <PageHeading text={title} title={title} />
          {ranges}
          {goodAt !== null && (
            <p className="metric-updated">
              {t('node-usage-updated', clock(goodAt))}
            </p>
          )}
          <span className="check">
            <label htmlFor="metric-live">{t('node-usage-live')}</label>
            <input
              type="checkbox"
              role="switch"
              id="metric-live"
              checked={live}
              onChange={(e) => toggle(e.target.checked)}
            />
            <span aria-hidden="true">
              {live ? t('node-usage-live-on') : t('node-usage-live-off')}
            </span>
          </span>
        </div>
        <p className="visually-hidden" role="status">
          {paused ? t('metric-figures-paused') : ''}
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
      </>
    )
  }

  const dialog = signIn.asking && (
    <SignInDialog onSignedIn={signedInAgain} onClose={() => signIn.close()} />
  )

  return { view, again, figures, bar, dialog }
}
