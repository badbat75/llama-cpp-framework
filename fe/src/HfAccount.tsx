// The Hugging Face account of the node, a section of Node info (fe/briefs/
// 33-hf-account.md, section 5, slice E1): what GET /api/hf/account says, the
// page's and the section's Read again, and Disconnect with its confirm in
// place. Connect and the device flow come with E2.
import {
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { textIn } from './node.ts'
import { RowConfirm } from './RowDelete.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'

const STATES = ['ok', 'refresh-failed', 'expired', 'none'] as const
type AccountState = (typeof STATES)[number]

/** The account as the reply sends it (api-contract.md M5c, brief 33 section
 * 2): the name null when there is none, the expiry in Unix seconds or null. */
export type Account = {
  configured: boolean
  account: string | null
  expiresAt: number | null
  state: AccountState
}

/** The largest number of seconds a date holds (ECMAScript's time value), so
 * the moment converts to a date without a range error. */
const MAX_SECONDS = 8.64e12 / 1000

/** The account of a 200 reply of the known shape; null for anything else,
 * which the section reads as a failed read (E1.4). */
function accountIn(body: unknown): Account | null {
  if (!isRecord(body)) return null
  const state = STATES.find((s) => s === body.state)
  if (state === undefined || typeof body.configured !== 'boolean') return null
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
  }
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
  | { kind: 'shown'; account: Account }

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
        <p className="muted">{t('hf-limit')}</p>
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
          <p>{t('hf-limit')}</p>
          <p>{t('hf-none')}</p>
        </>
      ) : (
        <p>{t('hf-not-configured')}</p>
      )}
    </>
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
  const [busy, setBusy] = useState(false)
  const [asking, setAsking] = useState(false)
  const [running, setRunning] = useState(false)
  const [refusal, setRefusal] = useState<string | null>(null)
  const mounted = useRef(true)
  // The number of the newest read sent: an answer to an older one is dropped.
  const latest = useRef(0)
  const reading = useRef(false)
  const deleting = useRef(false)
  const heading = useRef<HTMLHeadingElement>(null)
  const sectionRef = useRef<HTMLElement>(null)
  const disconnectButton = useRef<HTMLButtonElement>(null)

  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  /** One read's answer: the view takes the account, and the account is what
   * it returns; null for a failure, and for an answer that a newer read has
   * overtaken (a read sent before a disconnect does not bring it back). */
  const settle = useCallback(
    (out: Outcome, n: number): Account | null => {
      if (!mounted.current) return null
      if (out.kind === 'ended') {
        onSignedOut(out.reason)
        return null
      }
      if (n !== latest.current) return null
      if (out.kind === 'ok') {
        const { account } = out
        setView({ kind: 'shown', account })
        if (account.state === 'none') {
          // Nothing to disconnect: the confirm goes, and its refusal with it
          // (33 E1.10). The focus that was in the confirm goes to the h2 (E1.11).
          const inConfirm = sectionRef.current
            ?.querySelector('.confirm-group')
            ?.contains(document.activeElement)
          setAsking(false)
          setRefusal(null)
          if (inConfirm) heading.current?.focus()
        } else {
          // A connected account: the words of an earlier disconnect go (33 E1.12).
          setSaid('')
        }
        return account
      }
      setView((v) =>
        v.kind === 'shown' ? v : { kind: 'failed', key: out.key },
      )
      return null
    },
    [onSignedOut],
  )

  /** Sends a read, the newest one; resolves to the account it shows. */
  const read = useCallback((): Promise<Account | null> => {
    latest.current += 1
    const n = latest.current
    return readAccount().then((out) => settle(out, n))
  }, [settle])

  // At the mount, and at each Read again of the page.
  useEffect(() => {
    void read()
  }, [read, rereads])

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
        setView((v) =>
          v.kind === 'shown'
            ? {
                kind: 'shown',
                account: {
                  ...v.account,
                  account: null,
                  expiresAt: null,
                  state: 'none',
                },
              }
            : v,
        )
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

  const canDisconnect =
    view.kind === 'shown' &&
    (view.account.state === 'ok' ||
      view.account.state === 'refresh-failed' ||
      view.account.state === 'expired')

  return (
    <section ref={sectionRef} aria-labelledby={titleId} data-copy="skip">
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
            {view.key === 'client-unavailable'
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
      {view.kind === 'shown' && (
        <>
          <Sentences account={view.account} />
          {canDisconnect && (
            <div className="hf-actions">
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
            </div>
          )}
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
