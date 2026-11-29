// The instance page's Address section (fe/briefs/26-instance-profiles.md,
// 26.14): the host the instance listens on and its port, both the instance's
// (the record's, not the server profile's), and the button that writes them
// through `PUT /api/instances/<id>/address`. The page checks the two fields
// before it sends: the host is not empty and the port is a whole number from 1
// to 65535. A write answers the instances that run the address now (`running`):
// the status says a restart is needed (the page's own Restart is in its head). A
// refusal that names a field marks it and its text goes in the field's alert;
// every other one goes in the section's alert, with a Sign in when the session
// ended. The text is in strings/en_US.json.
import { useState } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { FieldError, Hint } from './Field.tsx'
import { t } from './strings.ts'

type Field = 'host' | 'port'

/** A write's answer: the instances that run the address now, or the text of
 * the refusal, the field it names and whether a Sign in belongs to it. */
type Written =
  | { ok: true; running: string[] }
  | { ok: false; text: string; field: Field | null; signIn: boolean }

/** The field a refusal names: the reply's own `field`, the Port for an address
 * in use (26.14). */
function fieldOf(key: string, body: unknown): Field | null {
  const named = isRecord(body) ? body.field : undefined
  if (named === 'hostname' || named === 'host') return 'host'
  if (named === 'port') return 'port'
  if (key === 'address-in-use' || key === 'invalid-port') return 'port'
  if (key === 'invalid-hostname') return 'host'
  return null
}

/** Writes the address: the page checked both fields. */
async function writeAddress(
  id: string,
  hostname: string,
  port: string,
): Promise<Written> {
  const failed = (text: string, field: Field | null = null, signIn = false) =>
    ({ ok: false, text, field, signIn }) as const
  try {
    const reply = await call(
      `/api/instances/${encodeURIComponent(id)}/address`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ hostname, port }),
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
      return failed(t('session-ended-retry'), null, true)
    if (sessionRevoked(reply)) return failed(t('session-revoked'))
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    const args = refusal?.args ?? []
    const field = fieldOf(key, reply.body)
    switch (key) {
      case 'address-in-use':
        return failed(t('api-address-in-use', ...args), field)
      case 'invalid-port':
        return failed(t('field-error-port'), field)
      case 'invalid-hostname':
        return failed(t('api-invalid-hostname', ...args), field)
      case 'client-no-instance':
        return failed(t('instance-not-found', args[0] ?? id))
      case 'client-not-authorized':
        return failed(t('api-client-not-authorized'))
      case 'client-unavailable':
        return failed(t('api-client-unavailable'))
      case 'client-service-failed':
        return failed(t('api-client-service-failed'))
      case 'client-timeout':
        // A 504 reached the manager: the write may have happened.
        return failed(t('write-timeout'))
      default:
        return failed(
          reply.status === 422 ? t('api-other', key) : t('request-failed'),
        )
    }
  } catch {
    return failed(t('request-failed'))
  }
}

/** The port the page sends: a whole number from 1 to 65535 in digits. */
function portIsValid(text: string): boolean {
  return /^\d+$/.test(text) && Number(text) >= 1 && Number(text) <= 65535
}

export function InstanceAddress({
  id,
  fieldId,
  hostname,
  port,
  onSignIn,
  onSaved,
}: {
  id: string
  /** The ids of the section's controls, as the page gives them. */
  fieldId: string
  /** The record's host, null when it sets none. */
  hostname: string | null
  /** The record's port, 0 when it has none. */
  port: number
  /** The alert's Sign in, opening the page's dialog for `controlId`. */
  onSignIn: (controlId: string) => void
  /** A save wrote: the page reads its instances list again. */
  onSaved: () => void
}) {
  const [host, setHost] = useState(hostname ?? '')
  const [portText, setPortText] = useState(port > 0 ? String(port) : '')
  // The page's checks, and the refusal that names a field: the text under it.
  const [errors, setErrors] = useState<Partial<Record<Field, string>>>({})
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const hostId = `${fieldId}-host`
  const portId = `${fieldId}-port`

  const clear = (field: Field) =>
    setErrors((prev) =>
      prev[field] === undefined ? prev : { ...prev, [field]: undefined },
    )

  const save = async () => {
    if (busy) return
    const hostName = host.trim()
    const portNumber = portText.trim()
    const found: Partial<Record<Field, string>> = {}
    if (hostName === '') found.host = t('field-error-required')
    if (!portIsValid(portNumber)) found.port = t('field-error-port')
    setAlert(null)
    setStatus('')
    if (found.host !== undefined || found.port !== undefined) {
      // The error is in the DOM, and names the field, before the focus lands.
      flushSync(() => setErrors(found))
      document
        .getElementById(found.host !== undefined ? hostId : portId)
        ?.focus()
      return
    }
    setErrors({})
    setBusy(true)
    const result = await writeAddress(id, hostName, portNumber)
    if (result.ok) {
      setStatus(
        result.running.length > 0
          ? t('instance-address-saved-restart', hostName, portNumber)
          : t('instance-address-saved', hostName, portNumber),
      )
      onSaved()
    } else if (result.field !== null) {
      // The words are rendered before the focus lands on the marked field.
      flushSync(() => setErrors({ [result.field!]: result.text }))
      document
        .getElementById(result.field === 'host' ? hostId : portId)
        ?.focus()
    } else {
      setAlert({ text: result.text, signIn: result.signIn })
    }
    setBusy(false)
  }

  const described = (field: Field, hint?: string) => {
    const ids = [
      hint,
      errors[field] === undefined ? undefined : `${fieldId}-${field}-error`,
    ]
    return ids.filter((one) => one !== undefined).join(' ') || undefined
  }

  return (
    <section className="instance-server-switch">
      <h2>{t('instance-address-title')}</h2>
      <div className="field">
        <div className="field-label">
          <label htmlFor={hostId}>{t('instance-address-host')}</label>
        </div>
        <div className="field-control">
          <input
            id={hostId}
            type="text"
            className="mono"
            value={host}
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            autoComplete="off"
            aria-describedby={described('host', `${hostId}-hint`)}
            aria-invalid={errors.host === undefined ? undefined : true}
            onChange={(e) => {
              setHost(e.target.value)
              clear('host')
            }}
          />
        </div>
        <Hint
          id={`${hostId}-hint`}
          text={t('instance-address-host-hint')}
          open
        />
        {errors.host !== undefined && (
          <FieldError id={`${fieldId}-host-error`} text={errors.host} alert />
        )}
      </div>
      <div className="field">
        <div className="field-label">
          <label htmlFor={portId}>{t('instance-address-port')}</label>
        </div>
        <div className="field-control">
          <input
            id={portId}
            type="text"
            className="number"
            inputMode="numeric"
            value={portText}
            aria-describedby={described('port')}
            aria-invalid={errors.port === undefined ? undefined : true}
            onChange={(e) => {
              setPortText(e.target.value)
              clear('port')
            }}
          />
        </div>
        {errors.port !== undefined && (
          <FieldError id={`${fieldId}-port-error`} text={errors.port} alert />
        )}
      </div>
      <button
        id={`${fieldId}-save`}
        type="button"
        className="secondary"
        aria-disabled={busy ? 'true' : undefined}
        onClick={() => void save()}
      >
        {t('instance-address-save')}
      </button>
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
          onClick={() => onSignIn(`${fieldId}-save`)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </section>
  )
}
