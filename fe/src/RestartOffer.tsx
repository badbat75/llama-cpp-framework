// The restart offer a save or a switch leaves where its answer says a restart
// is needed (fe/briefs/16-server-profiles-and-instances.md 17d, as its "17d
// check (2026-11-26)" amends it: 17d.1a, 17d.2a, 17d.3a, 17d.4a, 17d.9a): one
// secondary button per instance id, each sending the instance's restart, the
// answer of the click read in the offer's own status line and its failures
// told in an alert of its own. Brief 56 (fe/briefs/56-restart-offer-clears.md,
// RO.1 to RO.12) makes each button go once its restart is answered ok, and the
// offer leaves one paragraph once every id it listed has restarted: the page
// drops the sent id from its sentence (`onSent`), so the sentence names only
// the instances still to restart, and the paragraph, which takes the focus when
// the last focused button goes, says who is restarting until the surface's next
// edit or write. `useRestartOffer` is the offer's context, the one state every
// surface keeps: the ids a write left, and the ones its buttons sent. The
// instance is named by its display name (22 D4.37), read from the app's
// instance list; an id the list lacks shows as the id. A restart the session
// refuses says so with a Sign in: the sign-in the page keeps takes that alert
// away, and the page gives the focus back to the button whose restart was
// refused (17d review D1). The text is in strings/en_US.json.
import { Fragment, useEffect, useId, useRef, useState } from 'react'
import { Icon } from './Icon.tsx'
import { instanceHref } from './route.ts'
import { failureText, sendAction } from './run.ts'
import { t } from './strings.ts'

/** The offer's context (brief 56): the ids a write left to restart, in the
 * write's order, and the ones its buttons have sent. The context lives until
 * the surface's next edit or write, and an edit ends it once every id has
 * been sent: while any id is left, an undo of an edit brings back the
 * remaining buttons and the shrunk sentence, never a restarted instance's
 * button or name, and the paragraph the last restart leaves ends for good at
 * the next edit (RO.5). */
export function useRestartOffer(): {
  /** The write's ids, in its order; empty when no offer stands here. */
  ids: string[]
  /** The ids the buttons have sent, in the order of the clicks. */
  sent: string[]
  /** The ids still to restart, in the write's order. */
  pending: string[]
  /** A write's answer: a new offer; empty ids leave none. */
  answer: (ids: string[]) => void
  /** A restart answered ok: its button goes, the sentence drops its name. */
  sentOne: (id: string) => void
  /** An edit: the context goes once every id has been sent. */
  edited: () => void
  /** Discard: the context goes, as the phase move takes the offer today. */
  discarded: () => void
} {
  const [offer, setOffer] = useState<{ ids: string[]; sent: string[] }>({
    ids: [],
    sent: [],
  })
  const pending = offer.ids.filter((id) => !offer.sent.includes(id))
  return {
    ids: offer.ids,
    sent: offer.sent,
    pending,
    answer: (next) => setOffer({ ids: next, sent: [] }),
    sentOne: (id) =>
      setOffer((o) =>
        o.sent.includes(id) ? o : { ids: o.ids, sent: [...o.sent, id] },
      ),
    edited: () =>
      setOffer((o) => {
        const left = o.ids.filter((id) => !o.sent.includes(id))
        return left.length > 0 ? o : { ids: [], sent: [] }
      }),
    discarded: () => setOffer({ ids: [], sent: [] }),
  }
}

export function RestartOffer({
  ids,
  sent,
  nameOf,
  renewals,
  onChanged,
  onSent,
  onSignIn,
  chain,
  onChain,
}: {
  /** The write's ids, in its order: one button each while it waits. */
  ids: readonly string[]
  /** The ids a button has sent (56 RO.1): their buttons go. */
  sent: readonly string[]
  nameOf: (id: string) => string
  /** The page's sign-ins: the one its dialog kept drops the offer's alert. */
  renewals: number
  onChanged: () => void
  /** A restart answered ok (56 RO.1): the page drops the id from its sentence. */
  onSent: (id: string) => void
  /** The alert's Sign in, opening the page's dialog for `controlId`: the id of
   *  the button whose restart failed, so the page gives it the focus back. */
  onSignIn: (controlId: string) => void
  /** Brief 110: the ids the offer restarts itself, one after the other in this
   * order, once; their buttons stay away while they wait. */
  chain?: readonly string[]
  /** The chain is over: the ids that did not restart (RR110.6). */
  onChain?: (failed: string[]) => void
}) {
  const uid = useId()
  // The instance whose restart is in flight: every button of the offer is
  // switched off while it runs (17d.2).
  const [running, setRunning] = useState<string | null>(null)
  const [status, setStatus] = useState('')
  // The instance the status line says was sent: its name is a link (brief 118).
  const [statusSent, setStatusSent] = useState<string | null>(null)
  // The alert and the sign-in count it was raised at: a sign-in the page kept
  // raises that count, and the alert goes with it (17d review D1).
  const [alert, setAlert] = useState<{
    text: string
    signIn: boolean
    at: number
  } | null>(null)
  // The button a restart was made with, for the page's dialog (17d review D1).
  const used = useRef('')
  // The focused button that went (56 RO.6): set when its restart answers ok
  // and the focus is still on it, spent by the effect once the button is gone.
  const moved = useRef<string | null>(null)
  // The paragraph the offer leaves once every button has gone (56 RO.3).
  const left = useRef<HTMLParagraphElement>(null)
  const mounted = useRef(true)
  // The chain's ids still to send or in flight: they show no button (RR110.5).
  const [queued, setQueued] = useState<readonly string[]>(chain ?? [])
  const started = useRef<readonly string[] | undefined>(undefined)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])

  const restart = async (id: string, keepAlert = false): Promise<string> => {
    used.current = `${uid}-restart-${id}`
    // A chain goes on after the offer is gone; only its state updates stop
    // (brief 118, RC118.5).
    if (mounted.current) {
      setRunning(id)
      setStatus(t('restart-offer-running', nameOf(id)))
      setStatusSent(null)
      if (!keepAlert) setAlert(null)
    }
    const name = nameOf(id)
    const result = await sendAction(id, 'restart')
    if (!mounted.current) return result
    // 56 RO.6: the focus moves only when it is still on the button that goes:
    // the user may have moved it elsewhere while the restart ran.
    const hadFocus =
      document.activeElement === document.getElementById(used.current)
    setRunning(null)
    if (result === 'ok') {
      // 56 RO.1, RO.2: the button goes and the page's sentence drops the
      // name; the focus plan is spent after the re-render.
      moved.current = hadFocus ? id : null
      setStatus(t('restart-offer-sent', name))
      setStatusSent(id)
      onSent(id)
      onChanged()
      return result
    }
    // A restart that timed out leaves the instance's state unknown: the list is
    // read again (16 17d.2a, 17f.10).
    if (result === 'client-timeout') onChanged()
    setStatus('')
    setStatusSent(null)
    setAlert({
      text: failureText(name, result),
      signIn: result === 'signed-out' || result === 'revoked',
      at: renewals,
    })
    return result
  }

  // Brief 110: the restarts a rename's OK asked for, one after the other. One
  // that fails leaves its button and the next goes on; a session's refusal stops
  // the chain, and every id not sent keeps its button.
  useEffect(() => {
    if (chain === undefined || chain.length === 0 || started.current === chain)
      return
    started.current = chain
    void (async () => {
      const failed: string[] = []
      for (let at = 0; at < chain.length; at++) {
        const id = chain[at]!
        const result = await restart(id, failed.length > 0)
        if (mounted.current) setQueued((q) => q.filter((x) => x !== id))
        if (result !== 'ok') failed.push(id)
        if (
          result === 'signed-out' ||
          result === 'revoked' ||
          result === 'client-not-authorized'
        ) {
          failed.push(...chain.slice(at + 1))
          if (mounted.current) setQueued([])
          break
        }
      }
      if (mounted.current) onChain?.(failed)
    })()
  })

  // 56 RO.6: after the re-render the focused button is gone: the focus moves to
  // the next remaining button in the offer's order, else the previous one, else
  // to the paragraph. A focus elsewhere is not moved.
  useEffect(() => {
    const gone = moved.current
    if (gone === null) return
    moved.current = null
    const pending = ids.filter((id) => !sent.includes(id))
    const at = ids.indexOf(gone)
    const target =
      pending.find((id) => ids.indexOf(id) > at) ??
      [...pending].reverse().find((id) => ids.indexOf(id) < at)
    if (target !== undefined) {
      document.getElementById(`${uid}-restart-${target}`)?.focus()
      return
    }
    left.current?.focus()
  })

  if (ids.length === 0) return null
  const shown = alert === null || alert.at === renewals ? alert : null
  // 56 RO.3: every button has gone: the offer leaves one paragraph where it
  // was, plain text with no live role, naming the instances it restarted, in
  // its own order, and the focus takes it when the last focused button went.
  const pending = ids.filter((id) => !sent.includes(id))
  const ended = pending.length === 0
  const names = ids.map((id) => nameOf(id)).join(', ')
  const sentText =
    ids.length > 1
      ? t('restart-offer-sent-many', names)
      : t('restart-offer-sent', names)
  // RR110.5, RR110.11: a chain's one live status stays the same node from the
  // restarting words to the sent words, hidden once the paragraph shows them (the
  // last restart moves no focus, so the words are said here as well).
  const chained = chain !== undefined && chain.length > 0
  // RC118.1: each name of a visible sentence is a link to the instance's page;
  // the words around it are the string's, split at its {0}.
  const linked = (many: boolean, linkIds: readonly string[]) => {
    const [before = '', after = ''] = (
      many
        ? t('restart-offer-sent-many', '{0}')
        : t('restart-offer-sent', '{0}')
    ).split('{0}')
    return (
      <>
        {before}
        {linkIds.map((id, i) => (
          <Fragment key={id}>
            {i > 0 && ', '}
            <a href={instanceHref(id)}>{nameOf(id)}</a>
          </Fragment>
        ))}
        {after}
      </>
    )
  }
  return (
    <div className="restart-offer">
      {ended ? null : (
        <div className="restart-offer-buttons run-actions">
          {/* The row carries the run row's class beside its own (17d review
              D1): the run row's rules lay each verb's icon beside the words it
              says, and the offer's verbs are the same verbs. */}
          {pending
            .filter((id) => !queued.includes(id))
            .map((id) => (
              <button
                key={id}
                id={`${uid}-restart-${id}`}
                type="button"
                className="secondary"
                aria-disabled={running !== null ? 'true' : undefined}
                onClick={() => {
                  // A switched-off button sends nothing (16 17c.6a).
                  if (running !== null) return
                  void restart(id)
                }}
              >
                <Icon name="rotate-cw" />
                {t('restart-offer-button', nameOf(id))}
              </button>
            ))}
        </div>
      )}
      {ended ? (
        <p ref={left} tabIndex={-1} className="restart-offer-status">
          {linked(ids.length > 1, ids)}
        </p>
      ) : null}
      {ended && !chained ? null : (
        <p
          key="status"
          role="status"
          className={ended ? 'visually-hidden' : 'restart-offer-status'}
        >
          {ended
            ? sentText
            : statusSent !== null && status !== ''
              ? linked(false, [statusSent])
              : status}
        </p>
      )}
      {shown !== null && (
        <p role="alert" className="restart-offer-alert">
          {shown.text}
        </p>
      )}
      {shown?.signIn && (
        <button
          id={`${uid}-sign-in`}
          type="button"
          className="secondary"
          onClick={() => onSignIn(used.current)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </div>
  )
}
