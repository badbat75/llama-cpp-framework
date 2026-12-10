// The instance page's Instance profile section (fe/briefs/26-instance-profiles.md,
// 26.13), which replaces 17d's Server profile switch and the 17e Model profiles
// section: the instance profile the instance runs, as a link, and a select of
// every other instance profile with the button that writes the choice through
// `PUT /api/instances/<id>/profile`. The pool is read when the section appears
// and again after each switch and each sign-in. A write answers the instances
// that run the profile the record now names (`running`): the status says a
// restart is needed (the page's own Restart is in its head). Every refusal
// goes to the section's alert, with a Sign in when the session ended. The text
// is in strings/en_US.json.
import { useCallback, useEffect, useRef, useState } from 'react'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { Hint } from './Field.tsx'
import { readInstanceProfileIds, type ProfileIds } from './Instances.tsx'
import { NamesFailed, statusWithNames } from './NamesFailed.tsx'
import { NotConvergedRows } from './NotConverged.tsx'
import { useNames } from './names.ts'
import { instanceProfileHref } from './route.ts'
import type { RunCounts } from './run.ts'
import { t } from './strings.ts'
import { reasonWords, rowsOf, type NotConvergedRow } from './unfit.ts'

/** A write's answer: the instances that run the new profile now, or the text of
 * the refusal and whether a Sign in belongs to it. */
type Written =
  | { ok: true; running: string[]; unfit: NotConvergedRow[] }
  | { ok: false; text: string; signIn: boolean }

/** The refusal's text by its key (26.13, as 26.6): the instance profile that is
 * gone, the record's own refusals, and a 422 key the fe has no text for.
 * `nameOf` names the instance a download warning's args carry (brief 44, DW6b). */
function refusalText(
  status: number,
  key: string,
  args: string[],
  nameOf: (id: string) => string,
): string {
  switch (key) {
    case 'no-instance-profile-named':
      return t('api-no-instance-profile-named', ...args)
    case 'address-in-use':
      return t('api-address-in-use', ...args)
    case 'bff-port-in-use':
      return t('api-bff-port-in-use')
    case 'gateway-port-in-use':
      return t('api-gateway-port-in-use')
    case 'client-no-instance':
      return t('instance-gone')
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-unavailable':
      return t('api-client-unavailable')
    case 'client-service-failed':
      return t('api-client-service-failed')
    // A 504 reached the manager: the write may have happened (16 17f.10).
    case 'client-timeout':
      return t('write-timeout')
    // Brief 44 (DW6b): a switch that asks for a download the instance cannot
    // write: the model profile, the instance by name, the folder, the account.
    case 'models-dir-not-writable':
      return reasonWords({ key, args }, nameOf)
    default:
      return status === 422 ? t('api-other', key) : t('request-failed')
  }
}

/** Writes the switch: `profile` is the id chosen. */
async function writeSwitch(
  id: string,
  profile: string,
  nameOf: (id: string) => string,
): Promise<Written> {
  try {
    const reply = await call(
      `/api/instances/${encodeURIComponent(id)}/profile`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ instanceProfile: profile }),
      },
    )
    if (reply.ok) {
      const running =
        isRecord(reply.body) && Array.isArray(reply.body.running)
          ? reply.body.running.filter(
              (one): one is string => typeof one === 'string',
            )
          : []
      return {
        ok: true,
        running,
        unfit: rowsOf(reply.body),
      }
    }
    if (reply.status === 401)
      return { ok: false, text: t('session-ended-retry'), signIn: true }
    if (sessionRevoked(reply))
      return { ok: false, text: t('session-revoked'), signIn: false }
    const refusal = apiError(reply.body)
    return {
      ok: false,
      text: refusalText(
        reply.status,
        refusal?.key ?? '',
        refusal?.args ?? [],
        nameOf,
      ),
      signIn: false,
    }
  } catch {
    return { ok: false, text: t('request-failed'), signIn: false }
  }
}

export function InstanceProfileSection({
  id,
  fieldId,
  current,
  renewals,
  runs,
  onSignIn,
  onSwitched,
  nameOf: appNameOf,
}: {
  id: string
  /** The name of an instance id, for the rows a switch leaves (30 N2.8). */
  nameOf: (id: string) => string
  /** The ids of the section's controls, as the page gives them. */
  fieldId: string
  /** The instance profile the record names now, from the page's list. */
  current: string | null
  /** The page's sign-ins: each one reads the pool again. */
  renewals: number
  /** The page's head run actions (56 RO.14): the counters the restart line
   * ends on. */
  runs: RunCounts
  /** The alert's Sign in, opening the page's dialog for `controlId`. */
  onSignIn: (controlId: string) => void
  /** A switch wrote: the page reads its instances list again. */
  onSwitched: () => void
}) {
  // The pool, undefined while the read is awaited.
  const [pool, setPool] = useState<ProfileIds | undefined>(undefined)
  const [chosen, setChosen] = useState('')
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  // The rows the last switch left unapplied (30 N2.7): gone with the next one.
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The counters the last restart line was set with (56 RO.14): the line ends
  // when the head's run actions move both past them, a run clicked after the
  // line and answered 2xx. Null for the other lines, which no run ends.
  const [restartAt, setRestartAt] = useState<RunCounts | null>(null)
  // Read by the send's answer: the run counters when the answer arrives
  // (56 RO.14); the click's closure would hold the ones of its render.
  const runsNow = useRef(runs)
  useEffect(() => {
    runsNow.current = runs
  })

  const readAgain = useCallback(() => {
    void readInstanceProfileIds().then(setPool)
  }, [])

  // The pool of the opening, and of every sign-in the page answers.
  useEffect(() => {
    void readInstanceProfileIds().then(setPool)
  }, [renewals])

  // The name of a profile: the pool's row, else the app's store (28 V2a.5). A
  // profile with no name is not offered (28 V2b.3), and no id is shown (28 V2b.1).
  const names = useNames()
  const named: Record<string, string> =
    pool !== undefined && 'ids' in pool ? pool.names : {}
  const nameOf = (one: string): string | null =>
    named[one] ?? names.nameOf('instance', one)
  // Nothing is said while the first names read is awaited (28 V2a.3).
  const shownOf = (one: string): string =>
    nameOf(one) ?? (names.names === null ? '' : t('name-unread'))
  const others =
    pool !== undefined && 'ids' in pool
      ? pool.ids.filter((one) => one !== current && nameOf(one) !== null)
      : []
  // The others that have no name: when none is left to offer, names-failed says
  // why (28 V2b.3).
  const unnamedOthers =
    pool !== undefined &&
    'ids' in pool &&
    names.names !== null &&
    pool.ids.some((one) => one !== current && nameOf(one) === null)
  // The current profile's name is unread: names-failed and Read again sit under
  // its link (28 V2b.2).
  const currentUnread =
    current !== null &&
    pool !== undefined &&
    names.names !== null &&
    nameOf(current) === null
  const canSwitch = !busy && chosen !== ''
  // 56 RO.14: a head run clicked after the restart line and answered 2xx ends
  // it, both counters past the values the line was set with; a failed run
  // moves only `started`, and a run already in flight when the write answered
  // is counted in `restartAt`, so its answer ends nothing.
  const ended =
    restartAt !== null &&
    runs.started > restartAt.started &&
    runs.sent > restartAt.sent

  const send = async () => {
    if (!canSwitch) return
    const profile = chosen
    setBusy(true)
    setAlert(null)
    setStatus('')
    setUnfit([])
    const result = await writeSwitch(id, profile, appNameOf)
    if (result.ok) {
      setChosen('')
      // Its own row is not shown: the status and the header's notice say it
      // (30 N3.5). A row for this instance: its settings did not apply, which
      // the switch's own words would hide (30 N2.8).
      setUnfit(result.unfit.filter((row) => row.instance !== id))
      const unfitHere = result.unfit.some((row) => row.instance === id)
      const restart = !unfitHere && result.running.length > 0
      setStatus(
        unfitHere
          ? t('save-saved-unfit')
          : restart
            ? t('instance-profile-switched-restart', shownOf(profile))
            : t('instance-profile-switched', shownOf(profile)),
      )
      // 56 RO.14: the restart line is set with the counters as they are when
      // the answer arrives; the other lines end on no run.
      setRestartAt(
        restart
          ? { started: runsNow.current.started, sent: runsNow.current.sent }
          : null,
      )
      onSwitched()
      readAgain()
    } else {
      setAlert({ text: result.text, signIn: result.signIn })
    }
    setBusy(false)
  }

  return (
    <section className="instance-server-switch">
      <h2>{t('instance-profile-title')}</h2>
      {current !== null && pool !== undefined && (
        <p>
          <a href={instanceProfileHref(current)}>{shownOf(current)}</a>
        </p>
      )}
      <NamesFailed
        unread={currentUnread || (others.length === 0 && unnamedOthers)}
      />
      {others.length > 0 && (
        <div className="field">
          <div className="field-label">
            <label htmlFor={`${fieldId}-control`}>
              {t('instance-profile-switch-label')}
            </label>
          </div>
          <div className="field-control">
            <select
              id={`${fieldId}-control`}
              value={chosen}
              aria-disabled={busy || undefined}
              aria-describedby={`${fieldId}-hint`}
              onChange={(e) => {
                // The choice alone sends nothing.
                setChosen(e.target.value)
              }}
            >
              <option value="">{t('instance-profile-switch-choose')}</option>
              {others.map((one) => (
                <option key={one} value={one}>
                  {nameOf(one)}
                </option>
              ))}
            </select>
            <button
              id={`${fieldId}-switch`}
              type="button"
              className="secondary"
              aria-disabled={canSwitch ? undefined : 'true'}
              onClick={() => void send()}
            >
              {t('instance-profile-switch')}
            </button>
          </div>
          <Hint
            id={`${fieldId}-hint`}
            text={t('instance-profile-switch-hint')}
            open
          />
        </div>
      )}
      <p role="status" className="instance-server-switch-status">
        {statusWithNames(
          ended ? '' : status,
          currentUnread || (others.length === 0 && unnamedOthers),
          names.reading,
        )}
      </p>
      <NotConvergedRows rows={unfit} nameOf={appNameOf} />
      {alert !== null && (
        <p role="alert" className="instance-server-switch-alert">
          {alert.text}
        </p>
      )}
      {alert?.signIn && (
        <button
          id={`${fieldId}-sign-in`}
          type="button"
          className="secondary"
          onClick={() => onSignIn(`${fieldId}-switch`)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </section>
  )
}
