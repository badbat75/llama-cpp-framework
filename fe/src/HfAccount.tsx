// The Hugging Face account of the node, a section of the node page (fe/briefs/
// 33-hf-account.md, section 5 for the read and Disconnect, section 6 for the
// connect): what GET /api/hf/account says, the page's and the section's Read
// again, Disconnect with its confirm in place, and the device flow (the Waiting
// panel, its Copy code and Cancel, the polls of a pending or another session's
// flow).
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { Icon } from './Icon.tsx'
import { textIn } from './node.ts'
import { RowConfirm } from './RowDelete.tsx'
import type { SignedOut } from './session.ts'
import { StaleLine, useStaleState } from './StaleState.tsx'
import { t } from './strings.ts'

const STATES = ['ok', 'refresh-failed', 'expired', 'none'] as const
type AccountState = (typeof STATES)[number]

/** The flow a reply holds (33 section 2, A5): this session's pending one, another
 * session's, or this session's that has ended (its key picks the words).
 * `at` is the moment of the answer, on the local clock. */
type Flow =
  | {
      kind: 'pending'
      userCode: string
      verificationUri: string
      expiresIn: number
      at: number
    }
  | { kind: 'other' }
  | { kind: 'ended'; key: string | null }

type PendingFlow = Extract<Flow, { kind: 'pending' }>

/** The account as the reply sends it (api-contract.md M5c, brief 33 section
 * 2): the name null when there is none, the expiry in Unix seconds or null. */
export type Account = {
  configured: boolean
  account: string | null
  expiresAt: number | null
  state: AccountState
  flow: Flow | null
}

/** The largest number of seconds a date holds (ECMAScript's time value), so
 * the moment converts to a date without a range error. */
const MAX_SECONDS = 8.64e12 / 1000

/** The address a device code may name: the only page a code is sent to (E2.3). */
const VERIFY_PREFIX = 'https://huggingface.co/'

/** How often a pending or another session's flow is read again (E2.7). */
const POLL_MS = 5000

/** The last minute of a code's time: the time left is in minutes above it (E2.6). */
const LAST_MINUTE = 60

/** The flow of a reply: null for any shape the page does not know (a failed
 * read, E2.3); `{ flow: null }` when there is none. */
function flowOf(raw: unknown): { flow: Flow | null } | null {
  if (raw === undefined || raw === null) return { flow: null }
  if (!isRecord(raw)) return null
  if (raw.state === 'other') return { flow: { kind: 'other' } }
  if (raw.state === 'pending') {
    const { userCode, verificationUri, expiresIn } = raw
    if (
      typeof userCode !== 'string' ||
      userCode === '' ||
      typeof verificationUri !== 'string' ||
      !verificationUri.startsWith(VERIFY_PREFIX) ||
      typeof expiresIn !== 'number' ||
      !Number.isFinite(expiresIn)
    )
      return null
    return {
      flow: {
        kind: 'pending',
        userCode,
        verificationUri,
        expiresIn,
        at: Date.now(),
      },
    }
  }
  if (typeof raw.state !== 'string' || raw.state === '') return null
  return {
    flow: {
      kind: 'ended',
      key: typeof raw.key === 'string' ? raw.key : null,
    },
  }
}

/** The account of a 200 reply of the known shape; null for anything else,
 * which the section reads as a failed read (E1.4). */
function accountIn(body: unknown): Account | null {
  if (!isRecord(body)) return null
  const state = STATES.find((s) => s === body.state)
  if (state === undefined || typeof body.configured !== 'boolean') return null
  const flow = flowOf(body.flow)
  if (flow === null) return null
  const { expiresAt } = body
  return {
    configured: body.configured,
    account: textIn(body.account),
    expiresAt:
      typeof expiresAt === 'number' &&
      Number.isFinite(expiresAt) &&
      Math.abs(expiresAt) <= MAX_SECONDS
        ? expiresAt
        : null,
    state,
    flow: flow.flow,
  }
}

/** A flow the page polls: this session's pending one, or another session's. */
function pollable(account: Account): boolean {
  return account.flow?.kind === 'pending' || account.flow?.kind === 'other'
}

/** The state and the flow's kind together: a change of either clears the
 * alert of the last press (E2.1). */
function shapeOf(account: Account): string {
  return `${account.state}|${account.flow?.kind ?? '-'}`
}

/** The words of this session's flow that has ended (E2.8): its key's text, or
 * the generic one for a key the page does not know. */
function endedWords(key: string | null): string {
  if (key === 'hf-flow-denied') return t('api-hf-flow-denied')
  if (key === 'hf-flow-expired') return t('api-hf-flow-expired')
  if (key === 'hf-flow-ended') return t('api-hf-flow-ended')
  if (key === 'hf-scope-too-wide') return t('api-hf-scope-too-wide')
  if (key === 'hf-client-rejected') return t('api-hf-client-rejected')
  if (key === 'hf-bad-answer') return t('hf-auth-bad-answer')
  if (key === 'hf-unreachable') return t('api-hf-unreachable')
  if (key === 'client-unavailable') return t('api-client-unavailable')
  if (key === 'hf-tool-missing') return t('api-hf-tool-missing')
  return t('api-hf-flow-failed')
}

/** Whether the account shows Connect or Connect again (33 section 3). */
function connectable(account: Account): boolean {
  return (
    account.flow?.kind !== 'pending' &&
    account.flow?.kind !== 'other' &&
    account.configured &&
    account.state !== 'ok'
  )
}

/** Whether the account shows Disconnect (33 section 3). */
function disconnectable(account: Account): boolean {
  return (
    account.flow?.kind !== 'pending' &&
    (account.state === 'ok' ||
      account.state === 'refresh-failed' ||
      account.state === 'expired')
  )
}

/** The words of a refused Connect (E2.1). */
function connectRefusal(key: string | null): string {
  if (key === 'hf-flow-running') return t('api-hf-flow-running')
  if (key === 'hf-bad-answer') return t('hf-auth-bad-answer')
  if (key === 'hf-client-id-missing') return t('hf-not-configured')
  if (key === 'hf-client-id-invalid') return t('api-hf-client-id-invalid')
  if (key === 'hf-client-rejected') return t('api-hf-client-rejected')
  if (key === 'hf-flow-ended') return t('api-hf-flow-ended')
  if (key === 'hf-unreachable') return t('api-hf-unreachable')
  if (key === 'client-unavailable') return t('api-client-unavailable')
  if (key === 'hf-tool-missing') return t('api-hf-tool-missing')
  return t('request-failed')
}

/** Whether a code's seconds left are in its last minute, the time not over (E2.6). */
function inLastMinute(left: number): boolean {
  return left > 0 && left <= LAST_MINUTE
}

/** The whole seconds left of a code at `now`, rounded up (E2.6). */
function secondsLeft(seconds: number, at: number, now: number): number {
  return Math.ceil(seconds - Math.max(0, now - at) / 1000)
}

type Outcome =
  | { kind: 'ok'; account: Account }
  | { kind: 'failed'; key: string | null }
  | { kind: 'ended'; reason: SignedOut }

/** GET /api/hf/account, once: the account, the key of a failed reply, or the
 * sign-out a 401 or the manager's 403 asks for. */
async function readAccount(): Promise<Outcome> {
  try {
    const reply = await call('/api/hf/account')
    if (sessionRevoked(reply)) return { kind: 'ended', reason: 'revoked' }
    if (sessionEnded(reply)) return { kind: 'ended', reason: 'ended' }
    const account = reply.ok ? accountIn(reply.body) : null
    if (account !== null) return { kind: 'ok', account }
    return { kind: 'failed', key: apiError(reply.body)?.key ?? null }
  } catch {
    return { kind: 'failed', key: null }
  }
}

type View =
  | { kind: 'loading' }
  | { kind: 'failed'; key: string | null }
  | { kind: 'shown'; account: Account; note: string | null }

/** A sentence with its one placeholder set apart: the words around `{0}` stay
 * text, and the children take its place. The text is `t` given `{0}` itself. */
function Filled({ text, children }: { text: string; children: ReactNode }) {
  const [before, after] = text.split('{0}')
  return (
    <>
      {before}
      {children}
      {after}
    </>
  )
}

/** A moment as the page writes it: local time, to the minute (as node-read-at
 * does). */
function moment(seconds: number): string {
  return new Date(seconds * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
}

/** The sentences of a shown account, by its state (brief 33 section 3). */
function Sentences({ account }: { account: Account }) {
  const { state, configured, account: name, expiresAt } = account
  if (state === 'ok')
    return (
      <>
        <p>
          {name === null ? (
            t('hf-connected-unnamed')
          ) : (
            <Filled text={t('hf-connected', '{0}')}>
              <span className="mono">{name}</span>
            </Filled>
          )}
        </p>
        <p className="muted">{t('hf-intro')}</p>
      </>
    )
  if (state === 'refresh-failed')
    return (
      <>
        <p>
          {expiresAt === null ? (
            t('hf-refresh-failed-undated')
          ) : (
            <Filled text={t('hf-refresh-failed', '{0}')}>
              <time dateTime={new Date(expiresAt * 1000).toISOString()}>
                {moment(expiresAt)}
              </time>
            </Filled>
          )}
        </p>
        {!configured && <p>{t('hf-not-configured')}</p>}
      </>
    )
  if (state === 'expired')
    return (
      <>
        <p>{t('hf-expired')}</p>
        {!configured && <p>{t('hf-not-configured')}</p>}
      </>
    )
  return (
    <>
      <p>{t('hf-intro')}</p>
      {configured ? (
        <>
          <p>{t('hf-none')}</p>
        </>
      ) : (
        <p>{t('hf-not-configured')}</p>
      )}
    </>
  )
}

/** The time left of a code, in whole minutes; the last minute in words, and
 * the words of the time being over (E2.6). Ticks on the local clock. */
function Countdown({
  seconds,
  at,
  onLastMinute,
}: {
  seconds: number
  at: number
  onLastMinute: () => void
}) {
  const [now, setNow] = useState(() => Date.now())
  // A code already in its last minute on arrival is not announced (E2.6).
  const announced = useRef(inLastMinute(secondsLeft(seconds, at, now)))
  useEffect(() => {
    const id = setInterval(() => {
      const current = Date.now()
      setNow(current)
      const left = secondsLeft(seconds, at, current)
      // The status says the last minute once (E2.6), never again for this code.
      if (!announced.current && inLastMinute(left)) {
        announced.current = true
        onLastMinute()
      }
    }, 1000)
    return () => clearInterval(id)
  }, [seconds, at, onLastMinute])
  const left = secondsLeft(seconds, at, now)
  return (
    <p>
      {left <= 0
        ? t('hf-code-over')
        : left <= LAST_MINUTE
          ? t('hf-code-minute')
          : t('hf-code-minutes', String(Math.ceil(left / 60)))}
    </p>
  )
}

/** The Waiting panel (E2.2): the three steps, the time left, the note, the
 * stale-state region (brief 63 SL.11) and Cancel. The code is text,
 * selectable, and copied on request (E2.5). */
function WaitPanel({
  flow,
  stale,
  cancelling,
  titleRef,
  onCancel,
  onStatus,
  onLastMinute,
}: {
  flow: PendingFlow
  stale: Date | null
  cancelling: boolean
  titleRef: RefObject<HTMLHeadingElement | null>
  onCancel: () => void
  onStatus: (text: string) => void
  onLastMinute: () => void
}) {
  const uid = useId()
  const titleId = `${uid}-wait`
  const code = useRef<HTMLElement>(null)
  const copy = () => {
    const select = () => {
      const el = code.current
      if (el === null) return
      const range = document.createRange()
      range.selectNodeContents(el)
      const selection = window.getSelection()
      selection?.removeAllRanges()
      selection?.addRange(range)
    }
    const done = (ok: boolean) => {
      if (!ok) select()
      onStatus(ok ? t('hf-code-copied') : t('hf-code-copy-failed'))
    }
    if (navigator.clipboard === undefined) return done(false)
    navigator.clipboard.writeText(flow.userCode).then(
      () => done(true),
      () => done(false),
    )
  }
  return (
    <div role="group" aria-labelledby={titleId} className="hf-wait">
      <h3 id={titleId} tabIndex={-1} ref={titleRef}>
        {t('hf-wait-title')}
      </h3>
      <ol>
        <li>
          {t('hf-wait-open')}{' '}
          <a
            href={flow.verificationUri}
            target="_blank"
            rel="noopener noreferrer"
          >
            {flow.verificationUri}
          </a>
        </li>
        <li>
          {t('hf-wait-code')}
          <span className="hf-code">
            <strong className="mono" ref={code}>
              {flow.userCode}
            </strong>
            <button type="button" className="ot-add" onClick={copy}>
              <Icon name="copy" />
              <span className="visually-hidden">{t('hf-code-copy')}</span>
            </button>
          </span>
        </li>
        <li>{t('hf-wait-approve')}</li>
      </ol>
      <Countdown
        seconds={flow.expiresIn}
        at={flow.at}
        onLastMinute={onLastMinute}
      />
      <p className="muted">{t('hf-wait-note')}</p>
      {/* The stale-state region (brief 63 SL.11): always in the panel while it
          shows, empty while the state is fresh (4.1.3). */}
      <StaleLine since={stale} />
      <div className="hf-actions">
        <button
          type="button"
          className="secondary"
          aria-disabled={cancelling || undefined}
          onClick={onCancel}
        >
          {t('hf-cancel')}
        </button>
      </div>
    </div>
  )
}

/** The section: its h2 (the region's name), the status line, and what the
 * account's state shows. `rereads` counts the page's Read again: a change
 * reads the account again, without a remount (E1.5). */
export default function HfAccount({
  onSignedOut,
  rereads,
}: {
  onSignedOut: (reason: SignedOut) => void
  rereads: number
}) {
  const uid = useId()
  const titleId = `${uid}-title`
  const [view, setView] = useState<View>({ kind: 'loading' })
  const [said, setSaid] = useState('')
  const [alertText, setAlertText] = useState<string | null>(null)
  const [busy, setBusy] = useState(false)
  const [asking, setAsking] = useState(false)
  const [running, setRunning] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const [connecting, setConnecting] = useState(false)
  const [cancelling, setCancelling] = useState(false)
  // The stale-state line of the Waiting panel (brief 63 SL.11): the last good
  // answer's moment and the line's showing. The Connect answer that opened the
  // panel and every read the page shows (`settle`'s ok) are good answers; a
  // failed read ages the line. The guards `settle` runs first drop what the
  // page no longer shows, so a sign-out, a Cancel or a read a newer press
  // overtook call nothing; the line leaves with the panel either way.
  const { stale, good: goodAnswer, failed: failedRead } = useStaleState()
  const mounted = useRef(true)
  // The number of the newest read sent: an answer to an older one is dropped.
  const latest = useRef(0)
  const inFlight = useRef(0)
  const reading = useRef(false)
  const deleting = useRef(false)
  const connectBusy = useRef(false)
  const cancelBusy = useRef(false)
  // The account the page shows, read by the poll and the press handlers.
  const shown = useRef<Account | null>(null)
  // The paragraph the shown view holds for an ended flow (E2.8, E2.14).
  const noteShown = useRef<string | null>(null)
  // The status holds a 409's words over another session's flow (E2.12): an
  // applied read whose flow is not that one empties them.
  const runningWords = useRef(false)
  const shape = useRef('')
  const pollTimer = useRef<ReturnType<typeof setTimeout> | null>(null)
  // The read the poll timer sends: set by an effect, the read is defined later.
  const pollRead = useRef<() => void>(() => undefined)
  // Where the focus goes once the view it was asked for is on the screen.
  const focusNext = useRef<'connect' | 'panel' | null>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  const sectionRef = useRef<HTMLElement>(null)
  const disconnectButton = useRef<HTMLButtonElement>(null)
  const connectButton = useRef<HTMLButtonElement>(null)
  const panelTitle = useRef<HTMLHeadingElement>(null)

  const stopPolls = useCallback(() => {
    if (pollTimer.current !== null) clearTimeout(pollTimer.current)
    pollTimer.current = null
  }, [])

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
      stopPolls()
    }
  }, [stopPolls])

  const show = useCallback((account: Account, note: string | null) => {
    shown.current = account
    noteShown.current = note
    setView({ kind: 'shown', account, note })
  }, [])

  const announceLastMinute = useCallback(() => setSaid(t('hf-code-minute')), [])

  const schedulePoll = useCallback(() => {
    stopPolls()
    pollTimer.current = setTimeout(() => {
      pollTimer.current = null
      // A read in flight reads again itself when it ends (E2.7).
      if (inFlight.current === 0) pollRead.current()
    }, POLL_MS)
  }, [stopPolls])

  /** One read's answer: the view takes the account, and the account is what
   * it returns; null for a failure, and for an answer that a newer read or
   * press has overtaken (a read sent before a disconnect or a cancel does not
   * bring it back). */
  const settle = useCallback(
    (out: Outcome, n: number): Account | null => {
      if (!mounted.current) return null
      if (out.kind === 'ended') {
        // Signed out: the page ends here, its polls with it (E2.7).
        mounted.current = false
        onSignedOut(out.reason)
        return null
      }
      if (n !== latest.current) return null
      if (out.kind === 'ok') {
        // The good answer (63 SL.11): the moment the state on screen was read;
        // the line clears with it.
        goodAnswer()
        const { account } = out
        const before = shown.current
        if (before?.state === 'none' && account.state !== 'none') setSaid('')
        if (shape.current !== shapeOf(account)) {
          shape.current = shapeOf(account)
          setAlertText(null)
        }
        if (runningWords.current && account.flow?.kind !== 'other') {
          runningWords.current = false
          setSaid('')
        }
        // This session's flow has closed: its words, and the focus if it sat in
        // the panel (E2.7, E2.8).
        const closed =
          before?.flow?.kind === 'pending' && account.flow?.kind !== 'pending'
        // With state ok an ended flow is never shown (E2.14).
        const ended =
          account.flow?.kind === 'ended' && account.state !== 'ok'
            ? endedWords(account.flow.key)
            : null
        if (closed) {
          const inPanel =
            sectionRef.current
              ?.querySelector('.hf-wait')
              ?.contains(document.activeElement) === true
          if (inPanel) heading.current?.focus()
          if (ended !== null) setSaid(ended)
          else if (account.flow === null)
            setSaid(
              account.state === 'ok'
                ? t('hf-now-connected')
                : t('api-hf-flow-ended'),
            )
        }
        // The confirm goes when this session's flow is being approved, or when
        // there is nothing to disconnect (33 E1.10, E2.13); the focus that was in
        // it goes to the h2 (E1.11).
        if (account.flow?.kind === 'pending' || account.state === 'none') {
          const inConfirm =
            sectionRef.current
              ?.querySelector('.confirm-group:not(.hf-wait)')
              ?.contains(document.activeElement) === true
          if (inConfirm) heading.current?.focus()
          setAsking(false)
          setRefusal(null)
        }
        // A focused Connect or Disconnect that the account no longer shows
        // hands the focus to the h2 (E2.10).
        const focused = document.activeElement
        if (
          (focused === connectButton.current && !connectable(account)) ||
          (focused === disconnectButton.current && !disconnectable(account))
        )
          heading.current?.focus()
        // The paragraph of an ended flow is said once: a read of the same flow
        // keeps the one the view holds, and adds none beside the status (E2.14).
        const note =
          closed || account.state === 'ok'
            ? null
            : before?.flow?.kind === 'ended'
              ? noteShown.current
              : ended
        show(account, note)
        return account
      }
      // A failed read ages the line (63 SL.11); the guards above have already
      // dropped the answers the page no longer shows.
      failedRead()
      setView((v) =>
        v.kind === 'shown' ? v : { kind: 'failed', key: out.key },
      )
      return null
    },
    [onSignedOut, show, goodAnswer, failedRead],
  )

  /** Sends a read, the newest one; resolves to the account it shows. */
  const read = useCallback((): Promise<Account | null> => {
    stopPolls()
    latest.current += 1
    const n = latest.current
    inFlight.current += 1
    return readAccount().then((out) => {
      inFlight.current -= 1
      const account = settle(out, n)
      const cur = shown.current
      if (mounted.current && cur !== null && pollable(cur)) schedulePoll()
      return account
    })
  }, [settle, schedulePoll, stopPolls])

  useEffect(() => {
    pollRead.current = () => {
      void read()
    }
  }, [read])

  // At the mount, and at each Read again of the page.
  useEffect(() => {
    void read()
  }, [read, rereads])

  // Back on the page, a pending or another session's flow is read at once: the
  // user comes back from the approval tab (E2.7).
  useEffect(() => {
    const onVisible = () => {
      const cur = shown.current
      if (
        document.visibilityState === 'visible' &&
        inFlight.current === 0 &&
        cur !== null &&
        pollable(cur)
      )
        void read()
    }
    document.addEventListener('visibilitychange', onVisible)
    return () => document.removeEventListener('visibilitychange', onVisible)
  }, [read])

  // The focus asked for by a press, once the view it waits for is shown.
  useEffect(() => {
    const target = focusNext.current
    if (target === null) return
    focusNext.current = null
    const el = target === 'panel' ? panelTitle.current : connectButton.current
    ;(el ?? heading.current)?.focus()
  }, [view])

  /** Read again (E1.4): one read per press in flight. The focus goes to the h2
   * once the read has landed, and stays on the button when it fails again. */
  const readAgain = async () => {
    if (reading.current) return
    reading.current = true
    setBusy(true)
    try {
      if ((await read()) !== null) heading.current?.focus()
    } finally {
      reading.current = false
      if (mounted.current) setBusy(false)
    }
  }

  /** Cancel, Escape: the confirm closes and the focus goes back to Disconnect. */
  const cancel = () => {
    // Inert while the disconnect runs (its buttons are aria-disabled).
    if (deleting.current) return
    setAsking(false)
    setRefusal(null)
    disconnectButton.current?.focus()
  }

  /** Disconnect (E1.7): a 200 closes the confirm, shows no account until the
   * re-read lands, and says what happened; a refusal stays in the confirm. */
  const disconnect = async () => {
    if (deleting.current) return
    deleting.current = true
    setRunning(true)
    setRefusal(null)
    setSaid('')
    try {
      const reply = await call('/api/hf/account', { method: 'DELETE' })
      if (!mounted.current) return
      if (sessionRevoked(reply)) {
        onSignedOut('revoked')
        return
      }
      if (sessionEnded(reply)) {
        onSignedOut('ended')
        return
      }
      if (reply.ok) {
        const revoked = isRecord(reply.body) && reply.body.revoked === true
        setAsking(false)
        setSaid(
          revoked ? t('hf-disconnected') : t('hf-disconnected-not-revoked'),
        )
        const cur = shown.current
        if (cur !== null)
          show({ ...cur, account: null, expiresAt: null, state: 'none' }, null)
        heading.current?.focus()
        await read()
        return
      }
      const key = apiError(reply.body)?.key
      if (key === 'client-timeout') {
        setRefusal(t('write-timeout'))
        // The re-read shows no account: the status says why it is not connected.
        if ((await read())?.state === 'none') setSaid(t('write-timeout'))
        return
      }
      setRefusal(
        key === 'client-unavailable'
          ? t('api-client-unavailable')
          : t('request-failed'),
      )
    } catch {
      if (mounted.current) setRefusal(t('request-failed'))
    } finally {
      deleting.current = false
      if (mounted.current) setRunning(false)
    }
  }

  /** Connect, Connect again (E2.1): one POST per press in flight. A 202 shows
   * the Waiting panel with its focus; a refusal is an alert and the focus stays. */
  const connect = async () => {
    if (connectBusy.current) return
    connectBusy.current = true
    runningWords.current = false
    const pressed = shown.current
    if (pressed !== null) show(pressed, null)
    setConnecting(true)
    setAlertText(null)
    setSaid(t('hf-connecting'))
    latest.current += 1
    try {
      const reply = await call('/api/hf/account', { method: 'POST' })
      if (!mounted.current) return
      if (sessionRevoked(reply)) {
        onSignedOut('revoked')
        return
      }
      if (sessionEnded(reply)) {
        onSignedOut('ended')
        return
      }
      const flow = reply.ok ? (flowOf(reply.body)?.flow ?? null) : null
      const cur = shown.current
      if (flow?.kind === 'pending' && cur !== null) {
        // The 202 that opened the panel is the line's good answer (63 SL.11),
        // so a new Connect starts with an empty region.
        goodAnswer()
        setAsking(false)
        setRefusal(null)
        focusNext.current = 'panel'
        show({ ...cur, flow }, null)
        setSaid(t('hf-waiting'))
        schedulePoll()
        return
      }
      setSaid('')
      if (reply.ok) {
        setAlertText(t('hf-auth-bad-answer'))
        return
      }
      const key = apiError(reply.body)?.key ?? null
      setAlertText(connectRefusal(key))
      if (key === 'hf-flow-running') {
        const account = await read()
        if (account?.flow?.kind === 'other') {
          setAlertText(null)
          setSaid(t('api-hf-flow-running'))
          runningWords.current = true
        }
      }
    } catch {
      if (mounted.current) {
        setSaid('')
        setAlertText(t('request-failed'))
      }
    } finally {
      connectBusy.current = false
      if (mounted.current) setConnecting(false)
    }
  }

  /** Cancel of the Waiting panel (E2.9): the flow is stopped, then the account
   * is read again; nothing is lost, so there is no confirm. */
  const abandon = async () => {
    if (cancelBusy.current) return
    cancelBusy.current = true
    runningWords.current = false
    setCancelling(true)
    setAlertText(null)
    setSaid(t('hf-cancelling'))
    latest.current += 1
    try {
      const reply = await call('/api/hf/account/flow', { method: 'DELETE' })
      if (!mounted.current) return
      if (sessionRevoked(reply)) {
        onSignedOut('revoked')
        return
      }
      if (sessionEnded(reply)) {
        onSignedOut('ended')
        return
      }
      if (reply.ok) {
        const cur = shown.current
        if (cur !== null) {
          focusNext.current = 'connect'
          show({ ...cur, flow: null }, null)
        }
        setSaid(t('hf-cancelled'))
        const account = await read()
        if (account?.state === 'ok') setSaid(t('hf-now-connected'))
        return
      }
      if (apiError(reply.body)?.key === 'hf-flow-running') {
        setSaid(t('api-hf-flow-running'))
        await read()
        return
      }
      setSaid('')
      setAlertText(t('request-failed'))
    } catch {
      if (mounted.current) {
        setSaid('')
        setAlertText(t('request-failed'))
      }
    } finally {
      cancelBusy.current = false
      if (mounted.current) setCancelling(false)
    }
  }

  const failedKey = view.kind === 'failed' ? view.key : null
  const shownView = view.kind === 'shown' ? view : null
  const flow = shownView?.account.flow ?? null
  const own = flow?.kind === 'pending' ? flow : null
  const state = shownView?.account.state
  const canDisconnect = shownView !== null && disconnectable(shownView.account)
  const canConnect = shownView !== null && connectable(shownView.account)

  return (
    <section
      ref={sectionRef}
      aria-labelledby={titleId}
      className="hf-account"
      data-copy="skip"
    >
      <h2 id={titleId} tabIndex={-1} ref={heading}>
        {t('hf-title')}
      </h2>
      <p role="status" className="boot-status">
        {said}
      </p>
      {view.kind === 'loading' && (
        <p className="muted">{t('hf-account-loading')}</p>
      )}
      {view.kind === 'failed' && (
        <>
          <p>
            {failedKey === 'client-unavailable'
              ? t('api-client-unavailable')
              : t('hf-account-failed')}
          </p>
          <div className="hf-actions">
            <button
              type="button"
              className="secondary"
              aria-disabled={busy || undefined}
              onClick={() => void readAgain()}
            >
              {t('read-again')}
            </button>
          </div>
        </>
      )}
      {shownView !== null && (
        <>
          {flow?.kind === 'other' && <p>{t('hf-flow-other')}</p>}
          {(own === null ||
            state === 'refresh-failed' ||
            state === 'expired') && <Sentences account={shownView.account} />}
          {shownView.note !== null && <p>{shownView.note}</p>}
          {own !== null && (
            <WaitPanel
              flow={own}
              stale={stale}
              cancelling={cancelling}
              titleRef={panelTitle}
              onCancel={() => void abandon()}
              onStatus={setSaid}
              onLastMinute={announceLastMinute}
            />
          )}
          {(canConnect || canDisconnect) && (
            <div className="hf-actions">
              {canConnect && (
                <button
                  ref={connectButton}
                  type="button"
                  className="primary"
                  aria-disabled={connecting || undefined}
                  onClick={() => void connect()}
                >
                  {state === 'none' ? t('hf-connect') : t('hf-connect-again')}
                </button>
              )}
              {canDisconnect && (
                <button
                  ref={disconnectButton}
                  type="button"
                  className="secondary"
                  onClick={() => {
                    setRefusal(null)
                    setAsking(true)
                  }}
                >
                  {t('hf-disconnect')}
                </button>
              )}
            </div>
          )}
          {alertText !== null && <p role="alert">{alertText}</p>}
          {canDisconnect && asking && (
            <RowConfirm
              question={t('hf-disconnect-ask')}
              verb={t('hf-disconnect')}
              status={running ? t('hf-disconnecting') : ''}
              alert={refusal === null ? null : { text: refusal, signIn: false }}
              running={running}
              onConfirm={() => void disconnect()}
              onCancel={cancel}
              onSignIn={() => undefined}
            />
          )}
        </>
      )}
    </section>
  )
}
