// The save cycle the server profile forms share (ServerForm.tsx,
// StrataServerForm.tsx): the PUT and its answer, the status a saved answer
// leaves, the bar's alerts for an answer that saved nothing, the wiring of the
// bar's Reload and Sign in, and the bar with its restart offer and dialogs.
import { useRef } from 'react'
import { call } from './api.ts'
import { DiscardDialog } from './Dialog.tsx'
import { NotConvergedBar } from './NotConverged.tsx'
import type { RefusalTable } from './refusal.ts'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { sendFailure, saveAnswer, type SaveAnswer } from './save.ts'
import {
  SaveBar,
  useAsk,
  useSaveAlert,
  useSaveBarPadding,
  type SaveStatus,
} from './SaveBar.tsx'
import type { PageDelete } from './ServerForm.tsx'
import type { Session } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'
import type { NotConvergedRow } from './unfit.ts'

/** Writes the changed rows of a profile to its `url` (the server's or the
 * model profile's), and reads the answer by the page's own keys and table. */
export async function sendSave(
  url: string,
  revision: unknown,
  values: Record<string, unknown>,
  own: (key: string, args: string[]) => SaveAnswer | undefined,
  refusals: RefusalTable,
): Promise<SaveAnswer> {
  let reply
  try {
    reply = await call(url, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision, values }),
    })
  } catch (e) {
    // A timeout may have written the file (4.8, 47d).
    return { kind: 'failed', text: sendFailure(e) }
  }
  return saveAnswer(reply, own, refusals)
}

/** The status a saved answer leaves (26.12, 30 N2.1). */
export function savedPhase(
  answer: Extract<SaveAnswer, { kind: 'saved' }>,
): 'saved' | 'saved-restart' | 'saved-restart-ids' | 'saved-unfit' {
  return answer.restart.length > 0
    ? 'saved-restart-ids'
    : answer.running
      ? 'saved-restart'
      : answer.unfit.length > 0
        ? 'saved-unfit'
        : 'saved'
}

/** The bar's alert for an answer that saved nothing: the session's answers (36,
 * 36b), a change elsewhere, a failure; a refusal is the form's to place, by
 * `refuse`. */
export function reportUnsaved(
  answer: Exclude<SaveAnswer, { kind: 'saved' }>,
  alerts: ReturnType<typeof useSaveAlert>,
  refuse: (answer: Extract<SaveAnswer, { kind: 'refused' }>) => void,
) {
  switch (answer.kind) {
    case 'signed-out':
      alerts.sessionEnded(false)
      return
    case 'revoked':
      alerts.sessionEnded(true)
      return
    case 'changed-elsewhere':
      alerts.setAlert({
        text: t('api-server-changed-elsewhere'),
        action: 'reload',
      })
      return
    case 'refused':
      refuse(answer)
      return
    case 'failed':
      alerts.setAlert({ text: answer.text })
  }
}

/** The bar's Reload and Sign in: the padding ref, the ids, the two asks and the
 * sign-in that kept the page. The restart offer's button that asked for the
 * sign-in gets the focus back (17d review D1), else Save changes (36). */
export function useBarWiring(
  fid: string,
  dirty: boolean,
  onReload: () => void,
  onRenewed: (session: Session) => boolean,
  alerts: ReturnType<typeof useSaveAlert>,
) {
  const bar = useSaveBarPadding()
  const signInId = `${fid}-sign-in`
  const saveId = `${fid}-save`
  const askSignIn = useSignInDialog(signInId)
  const offerControl = useRef<string | null>(null)
  const askReload = useAsk(dirty, onReload, () =>
    document.getElementById(`${fid}-reload`)?.focus(),
  )
  /** A sign-in in the bar's dialog: the page stays only for the same user. */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    const control = offerControl.current
    offerControl.current = null
    askSignIn.close(control ?? saveId)
  }
  /** The restart offer's Sign in: the dialog gives the focus back to `control`. */
  function signInFor(control: string) {
    offerControl.current = control
    askSignIn.open()
  }
  return { bar, signInId, saveId, askSignIn, askReload, signedIn, signInFor }
}

/** The bar of a server profile form, its restart offer, and the two dialogs.
 * It is the form's last element, after every card, and the sheet sticks it to
 * the viewport's bottom edge, so Tab walks the fields before the bar (22 D2.5).
 * 22 D4.30 orders its group Discard, Save changes, Delete; 22 D4.11 keeps the
 * confirm in the bar. An engine no longer installed (98.10) draws the Delete
 * alone. */
export function ServerFormBar({
  fid,
  wiring,
  status,
  alerts,
  dirty,
  phase,
  unfit,
  offer,
  frozen,
  pageDelete,
  nameOf,
  renewals,
  onInstances,
  onDiscard,
  onSave,
}: {
  fid: string
  wiring: ReturnType<typeof useBarWiring>
  status: SaveStatus
  alerts: ReturnType<typeof useSaveAlert>
  dirty: boolean
  phase: SaveStatus
  unfit: NotConvergedRow[]
  offer: ReturnType<typeof useRestartOffer>
  frozen: boolean
  pageDelete?: PageDelete
  nameOf: (id: string) => string
  renewals: number
  onInstances: () => void
  onDiscard: () => void
  onSave: () => void
}) {
  const { bar, signInId, saveId, askSignIn, askReload } = wiring
  return (
    <>
      {frozen ? (
        <FrozenDelete pageDelete={pageDelete} />
      ) : (
        <SaveBar
          bar={bar}
          status={status}
          alert={alerts.alert}
          dirty={dirty}
          saving={phase === 'saving'}
          reloadId={`${fid}-reload`}
          onReload={
            alerts.alert?.action === 'reload' ? askReload.press : undefined
          }
          signInId={signInId}
          onSignIn={
            alerts.alert?.action === 'sign-in' ? askSignIn.open : undefined
          }
          saveId={saveId}
          onDiscard={onDiscard}
          onSave={onSave}
          deleteId={pageDelete?.id}
          deleteLabel={pageDelete?.label}
          onDelete={pageDelete?.onOpen}
          deleteDisabled={pageDelete?.disabled}
          deleteExpanded={pageDelete?.expanded}
          deleteHint={pageDelete?.reason}
          deleteReasonId={pageDelete?.reasonId}
          restartNames={offer.pending.map((one) => nameOf(one)).join(', ')}
        >
          {phase.startsWith('saved') && (
            <NotConvergedBar rows={unfit} nameOf={nameOf} />
          )}
          {!dirty && offer.ids.length > 0 && (
            <RestartOffer
              ids={offer.ids}
              sent={offer.sent}
              nameOf={nameOf}
              renewals={renewals}
              onChanged={onInstances}
              onSent={offer.sentOne}
              onSignIn={wiring.signInFor}
            />
          )}
          {pageDelete?.children}
        </SaveBar>
      )}
      {askReload.asking && (
        <DiscardDialog onKeep={askReload.keep} onDiscard={askReload.confirm} />
      )}
      {askSignIn.asking && (
        <SignInDialog
          onSignedIn={wiring.signedIn}
          onClose={() => askSignIn.close()}
        />
      )}
    </>
  )
}

/** The Delete of a profile whose engine is not installed (98.10): the bar's
 * Save is not drawn, the Delete and its confirm are. */
export function FrozenDelete({ pageDelete }: { pageDelete?: PageDelete }) {
  if (pageDelete === undefined) return null
  return (
    <div className="save-actions">
      <button
        id={pageDelete.id}
        type="button"
        className="secondary save-bar-delete"
        aria-disabled={pageDelete.disabled ? 'true' : undefined}
        aria-expanded={pageDelete.expanded ? 'true' : 'false'}
        onClick={pageDelete.disabled ? undefined : pageDelete.onOpen}
      >
        {pageDelete.label}
      </button>
      {pageDelete.children}
    </div>
  )
}
