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
import { useCallback, useEffect, useState } from 'react'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { Hint } from './Field.tsx'
import { readInstanceProfileIds, type ProfileIds } from './Instances.tsx'
import { instanceProfileHref } from './route.ts'
import { t } from './strings.ts'

/** A write's answer: the instances that run the new profile now, or the text of
 * the refusal and whether a Sign in belongs to it. */
type Written =
  { ok: true; running: string[] } | { ok: false; text: string; signIn: boolean }

/** The refusal's text by its key (26.13, as 26.6): the instance profile that is
 * gone, the record's own refusals, and a 422 key the fe has no text for. */
function refusalText(
  id: string,
  status: number,
  key: string,
  args: string[],
): string {
  switch (key) {
    case 'no-instance-profile-named':
      return t('api-no-instance-profile-named', ...args)
    case 'address-in-use':
      return t('api-address-in-use', ...args)
    case 'client-no-instance':
      return t('instance-not-found', args[0] ?? id)
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-unavailable':
      return t('api-client-unavailable')
    case 'client-service-failed':
      return t('api-client-service-failed')
    // A 504 reached the manager: the write may have happened (16 17f.10).
    case 'client-timeout':
      return t('write-timeout')
    default:
      return status === 422 ? t('api-other', key) : t('request-failed')
  }
}

/** Writes the switch: `profile` is the id chosen. */
async function writeSwitch(id: string, profile: string): Promise<Written> {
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
      return { ok: true, running }
    }
    if (reply.status === 401)
      return { ok: false, text: t('session-ended-retry'), signIn: true }
    if (sessionRevoked(reply))
      return { ok: false, text: t('session-revoked'), signIn: false }
    const refusal = apiError(reply.body)
    return {
      ok: false,
      text: refusalText(
        id,
        reply.status,
        refusal?.key ?? '',
        refusal?.args ?? [],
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
  onSignIn,
  onSwitched,
}: {
  id: string
  /** The ids of the section's controls, as the page gives them. */
  fieldId: string
  /** The instance profile the record names now, from the page's list. */
  current: string | null
  /** The page's sign-ins: each one reads the pool again. */
  renewals: number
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
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )

  const readAgain = useCallback(() => {
    void readInstanceProfileIds().then(setPool)
  }, [])

  // The pool of the opening, and of every sign-in the page answers.
  useEffect(() => {
    void readInstanceProfileIds().then(setPool)
  }, [renewals])

  const others =
    pool !== undefined && 'ids' in pool
      ? pool.ids.filter((one) => one !== current)
      : []
  const canSwitch = !busy && chosen !== ''

  const send = async () => {
    if (!canSwitch) return
    const profile = chosen
    setBusy(true)
    setAlert(null)
    setStatus('')
    const result = await writeSwitch(id, profile)
    if (result.ok) {
      setChosen('')
      setStatus(
        result.running.length > 0
          ? t('instance-profile-switched-restart', profile)
          : t('instance-profile-switched', profile),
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
      {current !== null && (
        <p>
          <a href={instanceProfileHref(current)}>{current}</a>
        </p>
      )}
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
                  {one}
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
        {status}
      </p>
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
