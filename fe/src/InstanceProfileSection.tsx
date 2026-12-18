// The instance page's Instance profile section (fe/briefs/26-instance-profiles.md,
// 26.13, and brief 90a), which replaces 17d's Server profile switch and the 17e
// Model profiles section: one select, "Profile in use", of every named instance
// profile of the pool with the one the instance runs selected, the button that
// writes the choice through `PUT /api/instances/<id>/profile`, and the link to
// the profile the instance runs. The pool is read when the section appears
// and again after each switch and each sign-in. A write answers the instances
// that run the profile the record now names (`running`): the status says a
// restart is needed (the page's own Restart is in its head). Every refusal
// goes to the section's alert, with a Sign in when the session ended. The text
// is in strings/en_US.json.
import { useCallback, useEffect, useRef, useState } from 'react'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { Hint } from './Field.tsx'
import { LLAMA } from './engines.ts'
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
  engine,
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
  /** The instance's engine: the select lists the profiles of that engine (98.8). */
  engine: string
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
  // The profile the last switch wrote, with the `current` it was written over:
  // it stands for `current` until the page's list has caught up (90.5).
  const [written, setWritten] = useState<{
    was: string | null
    profile: string
  } | null>(null)
  // The `current` the stand-in was last checked against: when the page's list
  // moves to another profile, the stand-in is gone (90a review).
  const [seenCurrent, setSeenCurrent] = useState(current)
  if (seenCurrent !== current) {
    setSeenCurrent(current)
    setWritten(null)
  }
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
  // The profile the instance runs now (90.5).
  const running =
    written !== null && written.was === current ? written.profile : current
  const listed =
    pool !== undefined && 'ids' in pool
      ? pool.ids.filter((one) => (pool.engines[one] ?? LLAMA) === engine)
      : []
  const runsListed = running !== null && listed.includes(running)
  const others = listed.filter((one) => one !== running && nameOf(one) !== null)
  // The select is drawn whenever it would hold an option: the running profile
  // or a named one (90.22, 90.23). A pool of one is drawn like a pool of ten.
  // While the names read is pending nothing is drawn (90.22 names pending).
  const showSwitch =
    names.names !== null &&
    listed.some((one) => one === running || nameOf(one) !== null)
  // The others that have no name: when none is left to offer, names-failed says
  // why (28 V2b.3).
  const unnamedOthers =
    pool !== undefined &&
    'ids' in pool &&
    names.names !== null &&
    listed.some((one) => one !== running && nameOf(one) === null)
  const unnamedLeft = others.length === 0 && unnamedOthers
  // The current profile's name is unread: names-failed and Read again sit under
  // the field (28 V2b.2).
  const currentUnread =
    running !== null &&
    pool !== undefined &&
    names.names !== null &&
    nameOf(running) === null
  // The select shows the choice, else the profile the instance runs (90.1).
  const shownChoice = chosen !== '' ? chosen : runsListed ? running : ''
  // The button is on only for a different profile, and never while a write is
  // in flight (90.3).
  const canSwitch = !busy && chosen !== '' && chosen !== running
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
      setWritten({ was: current, profile })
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

  // Beside the switch when its field is drawn, else after the section's rows.
  const statusLine = (
    <p role="status" className="instance-server-switch-status">
      {statusWithNames(
        ended ? '' : status,
        currentUnread || unnamedLeft,
        names.reading,
      )}
    </p>
  )
  const alertLines = (
    <>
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
    </>
  )

  return (
    <section className="instance-server-switch">
      <h2>{t('instance-profile-title')}</h2>
      {running !== null &&
        pool !== undefined &&
        names.names !== null &&
        !showSwitch && (
          <p>
            <a href={instanceProfileHref(running)}>{shownOf(running)}</a>
          </p>
        )}
      {showSwitch && (
        <div className="field">
          <div className="field-label">
            <label htmlFor={`${fieldId}-control`}>
              {t('instance-profile-switch-label')}
            </label>
          </div>
          <div className="field-control">
            <select
              id={`${fieldId}-control`}
              value={shownChoice}
              aria-disabled={busy || undefined}
              aria-describedby={`${fieldId}-hint`}
              onChange={(e) => {
                // The choice alone sends nothing.
                setChosen(e.target.value)
              }}
            >
              {!runsListed && (
                <option value="">{t('instance-profile-switch-choose')}</option>
              )}
              {listed
                .filter((one) => one === running || nameOf(one) !== null)
                .map((one) => (
                  <option key={one} value={one}>
                    {shownOf(one)}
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
            {running !== null && runsListed && shownChoice !== '' && (
              <a href={instanceProfileHref(shownChoice)}>
                {t('instance-profile-open')}
              </a>
            )}
          </div>
          <Hint
            id={`${fieldId}-hint`}
            text={t('instance-profile-switch-hint')}
            open
          />
          {statusLine}
          {alertLines}
        </div>
      )}
      <NamesFailed unread={currentUnread || unnamedLeft} />
      {!showSwitch && statusLine}
      <NotConvergedRows rows={unfit} nameOf={appNameOf} />
      {!showSwitch && alertLines}
    </section>
  )
}
