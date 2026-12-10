// The Gateway page of the Settings group (#/settings/gateway, fe/briefs/36-settings.md,
// slice NS3b; fe/briefs/58-gateway-switch.md, slice NS7c): the gateway's on/off
// Switch, its state beside it, the outcome said in place, Source and Address
// read only, and the address's exposure said before the click. The Switch
// writes at once (PUT /api/gateway/enabled, {"enabled": bool}); the 200's state
// replaces the page's, and a transitional one is read back every second until
// it settles or a minute passes. The address and the source stay the arrival
// read's: one GET /api/settings at every arrival, nothing polls while idle.
import { useEffect, useRef, useState } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import {
  loopback,
  Notice,
  settingIn,
  SettingsPage,
  SettingDd,
  type Setting,
} from './Settings.tsx'
import { StateShape, stateLabel } from './StateBadge.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'
import { Value } from './Value.tsx'

type Gateway = {
  listen: Setting
  installed: boolean
  enabled: boolean
  state: string
  source: string
}

/** The unit half of the page: what the Switch shows and the state beside it. */
type Unit = { enabled: boolean; state: string }

/** `settings` and the gateway's unit read into the page's shape, null when one
 * of the parts it shows is missing or of another type. */
function gatewayIn(body: unknown): Gateway | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const listen = settingIn(body.settings['gateway.listen'])
  const unit = body.gateway
  if (listen === null || !isRecord(unit)) return null
  if (
    typeof unit.installed !== 'boolean' ||
    typeof unit.enabled !== 'boolean' ||
    typeof unit.state !== 'string' ||
    typeof body.gatewaySource !== 'string'
  )
    return null
  return {
    listen,
    installed: unit.installed,
    enabled: unit.enabled,
    state: unit.state,
    source: body.gatewaySource,
  }
}

/** The unit of the write's 200 answer or of a GET /api/settings body: null
 * when the body carries no gateway of that shape. */
function unitIn(body: unknown): Unit | null {
  if (!isRecord(body)) return null
  const unit = body.gateway === undefined ? body : body.gateway
  if (
    !isRecord(unit) ||
    typeof unit.enabled !== 'boolean' ||
    typeof unit.state !== 'string'
  )
    return null
  return { enabled: unit.enabled, state: unit.state }
}

/** The read-back (brief 58 GS.5): a read every second, the first 50 ms early
 *  so the answer and the page it redraws (a settled state, a sign-out) are on
 *  screen before the wait's second ends; and the minute the read-back ends
 *  at, counted from the 200. */
const FOLLOW_MS = 950
const FOLLOW_LIMIT_MS = 60_000

/** The states that end the action (brief 58 GS.5): any other word is followed
 * until it settles or the minute passes. */
function settled(state: string): boolean {
  return state === 'active' || state === 'inactive' || state === 'failed'
}

/** The outcome of a settled unit (GS.5): the status to read, or the alert when
 * the start failed (the status then empty). */
function outcome(unit: Unit): { status: string; alert: string | null } {
  if (!unit.enabled)
    return { status: t('settings-gateway-turned-off'), alert: null }
  if (unit.state === 'active')
    return { status: t('settings-gateway-turned-on'), alert: null }
  return { status: '', alert: t('settings-gateway-failed') }
}

/** The note of a unit no action of this page has touched (GS.6, GS.7): the
 * start that failed, a start outside the page, a stop outside it; null when
 * the unit says nothing of the kind. */
function outsideNote(unit: Unit): string | null {
  if (unit.enabled && unit.state === 'failed')
    return t('settings-gateway-failed')
  if (!unit.enabled && (unit.state === 'active' || unit.state === 'activating'))
    return t('settings-gateway-started-by-hand')
  if (unit.enabled && unit.state === 'inactive')
    return t('settings-gateway-stopped-by-hand')
  return null
}

/** The page's body: the Switch and its state, the outcome lines, the facts and
 * the exposure lines. The unit moves with the page's own writes and their
 * read-backs; the address and the source stay the arrival read's. */
function GatewayBody({
  gateway,
  onSignedOut,
}: {
  gateway: Gateway
  onSignedOut: (reason: SignedOut) => void
}) {
  const [unit, setUnit] = useState<Unit>({
    enabled: gateway.enabled,
    state: gateway.state,
  })
  // The write or its follow-up runs: the Switch is aria-disabled meanwhile.
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<string | null>(null)
  // An action of this page has run: the click cleared the note of a change
  // outside the page (GS.3), and it does not come back (GS.6: the alert wins).
  const [acted, setActed] = useState(false)
  // The 422 read the gateway away (GS.8): the not-installed paragraph takes
  // the page and the focus.
  const [gone, setGone] = useState(false)
  const goneRef = useRef<HTMLParagraphElement>(null)
  const live = useRef(true)
  const follow = useRef<ReturnType<typeof setInterval> | null>(null)
  const followLimit = useRef<ReturnType<typeof setTimeout> | null>(null)
  const reading = useRef(false)

  useEffect(() => {
    live.current = true
    return () => {
      live.current = false
      if (follow.current !== null) clearInterval(follow.current)
      if (followLimit.current !== null) clearTimeout(followLimit.current)
    }
  }, [])

  useEffect(() => {
    if (gone) goneRef.current?.focus()
  }, [gone])

  const stopFollow = () => {
    if (follow.current !== null) {
      clearInterval(follow.current)
      follow.current = null
    }
    if (followLimit.current !== null) {
      clearTimeout(followLimit.current)
      followLimit.current = null
    }
  }

  /** Ends the action with its outcome (GS.5). */
  const finish = ({
    status,
    alert,
  }: {
    status: string
    alert: string | null
  }) => {
    setStatus(status)
    setAlert(alert)
    setBusy(false)
  }

  /** A refusal (GS.8): the Switch back to the value the page last read, the
   * status empty, the refusal's text in the alert, the focus on the Switch. */
  const refuse = (text: string, back: boolean) => {
    setUnit((u) => ({ ...u, enabled: back }))
    setStatus('')
    setAlert(text)
    setBusy(false)
    document.getElementById('settings-gateway-switch')?.focus()
  }

  /** One follow-up read (GS.5): null for a read that answered nothing usable,
   * which is silent and lets the next tick read again; a dead session ends the
   * page as every read does. */
  const readUnit = async (): Promise<Unit | null> => {
    let reply: Reply
    try {
      reply = await call('/api/settings')
    } catch {
      return null
    }
    if (sessionEnded(reply)) {
      stopFollow()
      onSignedOut('ended')
      return null
    }
    if (sessionRevoked(reply)) {
      stopFollow()
      onSignedOut('revoked')
      return null
    }
    return reply.ok ? unitIn(reply.body) : null
  }

  /** The read-back after a 200 (GS.5): a settled state ends the action, a
   *  transitional one is read every second until it settles or the minute,
   *  armed at the 200, passes. While one read is in flight a tick reads
   *  nothing, and a read answered after the follow stopped lands nowhere. */
  const followUp = (first: Unit) => {
    setUnit(first)
    if (settled(first.state)) {
      finish(outcome(first))
      return
    }
    follow.current = setInterval(() => {
      if (reading.current) return
      reading.current = true
      void (async () => {
        const fresh = await readUnit()
        reading.current = false
        if (follow.current === null || !live.current || fresh === null) return
        setUnit(fresh)
        if (settled(fresh.state)) {
          stopFollow()
          finish(outcome(fresh))
        }
      })()
    }, FOLLOW_MS)
    followLimit.current = setTimeout(() => {
      stopFollow()
      setStatus(t('settings-gateway-timeout'))
      setBusy(false)
    }, FOLLOW_LIMIT_MS)
  }

  /** The 422 gateway-not-installed (GS.8): no alert; the page reads again and
   * renders the not-installed paragraph, which takes the focus. */
  const goneNow = async () => {
    let reply: Reply | null
    try {
      reply = await call('/api/settings')
    } catch {
      reply = null
    }
    if (!live.current) return
    if (reply !== null && sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (reply !== null && sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    setStatus('')
    setGone(true)
    setBusy(false)
  }

  /** The write's refusal text (GS.8): the service's refusal, the client's
   * unavailability, a 422's other key with api-other, and request-failed for
   * any other answer. */
  const refusalText = (reply: Reply, key: string): string => {
    switch (key) {
      case 'client-service-failed':
        return t('settings-gateway-service-failed')
      case 'client-unavailable':
        return t('api-client-unavailable')
      default:
        return reply.status === 422 && key !== ''
          ? t('api-other', key)
          : t('request-failed')
    }
  }

  /** One click of the Switch (GS.3, GS.4): the asked state shows at once, the
   * write runs, and its answer reads back. */
  const toggle = async (next: boolean) => {
    if (busy) return
    const before = unit.enabled
    setActed(true)
    setAlert(null)
    setStatus(
      next
        ? t('settings-gateway-turning-on')
        : t('settings-gateway-turning-off'),
    )
    setUnit((u) => ({ ...u, enabled: next }))
    setBusy(true)
    let reply: Reply
    try {
      reply = await call('/api/gateway/enabled', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ enabled: next }),
      })
    } catch {
      // A network failure or the write's time limit (GS.8).
      refuse(t('request-failed'), before)
      return
    }
    if (!live.current) return
    if (sessionEnded(reply)) {
      onSignedOut('ended')
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (!reply.ok) {
      const key = apiError(reply.body)?.key ?? ''
      if (reply.status === 422 && key === 'gateway-not-installed') {
        void goneNow()
        return
      }
      if (key === 'client-timeout') {
        // The write may have landed: one read sets the Switch and the state
        // from what the manager holds (GS.8).
        refuse(t('write-timeout'), before)
        setBusy(true)
        const fresh = await readUnit()
        if (!live.current) return
        if (fresh !== null) setUnit(fresh)
        setBusy(false)
        document.getElementById('settings-gateway-switch')?.focus()
        return
      }
      refuse(refusalText(reply, key), before)
      return
    }
    const answer = unitIn(reply.body)
    if (answer === null) {
      refuse(t('request-failed'), before)
      return
    }
    followUp(answer)
  }

  if (!gateway.installed || gone) {
    return (
      <>
        <p className="intro">{t('settings-gateway-page-intro')}</p>
        <p ref={goneRef} tabIndex={-1}>
          {t('settings-gateway-not-installed')}
        </p>
      </>
    )
  }

  const note = acted ? null : outsideNote(unit)
  return (
    <>
      <p className="intro">{t('settings-gateway-page-intro')}</p>
      <div className="gateway-switch">
        <span className="check">
          <input
            type="checkbox"
            role="switch"
            id="settings-gateway-switch"
            aria-labelledby="page-heading"
            aria-describedby="settings-gateway-state settings-gateway-hint"
            checked={unit.enabled}
            aria-disabled={busy || undefined}
            onChange={(e) => {
              void toggle(e.target.checked)
            }}
          />
          <span id="settings-gateway-word" aria-hidden="true">
            {unit.enabled ? t('instances-boot-on') : t('instances-boot-off')}
          </span>
        </span>
        <span id="settings-gateway-state">
          <StateShape state={unit.state} />
          {stateLabel(unit.state)}
        </span>
      </div>
      <p id="settings-gateway-hint" className="intro">
        {t('settings-gateway-hint')}
      </p>
      <p role="status" id="settings-gateway-status">
        {status}
      </p>
      {note !== null && <p id="settings-gateway-note">{note}</p>}
      {alert !== null && (
        <p role="alert" id="settings-gateway-alert" className="save-alert">
          {alert}
        </p>
      )}
      <dl className="assets">
        <dt>{t('settings-source')}</dt>
        {gateway.source === 'manager' ? (
          <dd>{t('settings-gateway-source-manager')}</dd>
        ) : (
          <Value value={gateway.source} />
        )}
        <dt>{t('settings-address')}</dt>
        <SettingDd setting={gateway.listen} />
        <dd>
          {/* The handler moves the hash at once: a browser moves it with the
              click's own effect, jsdom in a task queued behind the click.
              The queued task then finds the address already there and does
              nothing. */}
          <a
            id="settings-gateway-address-change"
            href="#/settings/network"
            onClick={() => {
              window.location.hash = '#/settings/network'
            }}
          >
            {t('settings-gateway-address-change')}
          </a>
        </dd>
      </dl>
      {loopback(gateway.listen.effective) ? (
        <p className="intro">{t('instance-address-local')}</p>
      ) : gateway.listen.effective !== null ? (
        <p className="intro">{t('settings-gateway-network')}</p>
      ) : null}
      <Notice reason={gateway.listen.reason} />
      <p className="intro">
        {t('settings-gateway-keys')}{' '}
        <code>{t('settings-gateway-keys-command')}</code>
      </p>
    </>
  )
}

export default function SettingsGateway({
  onSignedOut,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
}) {
  return (
    <SettingsPage
      title={t('settings-gateway-title')}
      check={gatewayIn}
      onSignedOut={onSignedOut}
    >
      {(gateway) => <GatewayBody gateway={gateway} onSignedOut={onSignedOut} />}
    </SettingsPage>
  )
}
