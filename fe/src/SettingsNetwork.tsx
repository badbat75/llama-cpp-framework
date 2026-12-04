// The Network page of the Settings group (#/settings/network, fe/briefs/36-settings.md,
// slice NS3): the web UI's address, the gateway's address and the instances'
// port range, read only, from one GET /api/settings at every arrival and at
// each Read again. The values change only by a save, so nothing polls.
import { useEffect, useRef, useState } from 'react'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { Icon } from './Icon.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Lines, Loading } from './Skeleton.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'
import { Value } from './Value.tsx'

/** One setting as the bff sends it: the file's line, what the reader uses, and
 * why the file's value is refused, each null when there is none. */
type Setting = {
  value: string | null
  effective: string | null
  reason: { key: string; args: string[] } | null
}

type Settings = {
  web: Setting
  gateway: Setting
  ports: Setting
  gatewayInstalled: boolean
}

/** The page's read: the settings, or the one of two failures it words. */
type Read = { settings: Settings } | { unavailable: boolean }

const text = (v: unknown): string | null | undefined =>
  v === null || typeof v === 'string' ? v : undefined

function settingIn(v: unknown): Setting | null {
  if (!isRecord(v)) return null
  const value = text(v.value)
  const effective = text(v.effective)
  if (value === undefined || effective === undefined) return null
  let reason: Setting['reason'] = null
  if (v.reason !== null) {
    const found = apiError(v.reason)
    if (found === null) return null
    reason = found
  }
  return { value, effective, reason }
}

/** `settings` read into the page's shape, null when it lacks one of the three
 * settings this page shows or holds a value of another type. */
function settingsIn(body: unknown): Settings | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const web = settingIn(body.settings['web.listen'])
  const gateway = settingIn(body.settings['gateway.listen'])
  const ports = settingIn(body.settings['node.engine-ports'])
  if (web === null || gateway === null || ports === null) return null
  const unit = body.gateway
  return {
    web,
    gateway,
    ports,
    gatewayInstalled: !(isRecord(unit) && unit.installed === false),
  }
}

async function readSettings(
  onSignedOut: (reason: SignedOut) => void,
): Promise<Read | null> {
  try {
    const reply = await call('/api/settings')
    const revoked = sessionRevoked(reply)
    if (sessionEnded(reply) || revoked) {
      onSignedOut(revoked ? 'revoked' : 'ended')
      return null
    }
    if (!reply.ok)
      return {
        unavailable: apiError(reply.body)?.key === 'client-unavailable',
      }
    const settings = settingsIn(reply.body)
    return settings === null ? { unavailable: false } : { settings }
  } catch {
    return { unavailable: false }
  }
}

/** The texts of the refusals a setting's file value can carry; any other key
 * is shown with api-other. */
const REASONS: Record<string, (args: string[]) => string> = {
  'engine-ports-invalid': (args) => t('api-engine-ports-invalid', ...args),
  'node-listen-invalid': (args) => t('api-node-listen-invalid', ...args),
  'node-file-unreadable': (args) => t('api-node-file-unreadable', ...args),
}

function reasonText({ key, args }: { key: string; args: string[] }): string {
  return Object.hasOwn(REASONS, key) ? REASONS[key]!(args) : t('api-other', key)
}

/** True of `ip:port` whose host is a loopback address (127.0.0.0/8, ::1). */
function loopback(address: string | null): boolean {
  if (address === null) return false
  const host = address
    .slice(0, address.lastIndexOf(':'))
    .replace(/^\[|\]$/g, '')
  return /^127(\.\d{1,3}){3}$/.test(host) || host === '::1'
}

function Row({ label, setting }: { label: string; setting: Setting }) {
  return (
    <dl className="assets">
      <dt>{label}</dt>
      {setting.effective !== null && setting.value === null ? (
        <dd>
          <span className="mono">{setting.effective}</span>{' '}
          <span className="muted">{t('settings-default')}</span>
        </dd>
      ) : (
        <Value value={setting.effective} />
      )}
    </dl>
  )
}

/** One component's section: its heading, its intro, its value and, after the
 * value, the notes (nobody acted, so no alert). */
function Section({
  title,
  intro,
  label,
  setting,
}: {
  title: string
  intro: string
  label: string
  setting: Setting
}) {
  return (
    <>
      <h2>{title}</h2>
      <p className="intro">{intro}</p>
      <Row label={label} setting={setting} />
      {loopback(setting.effective) && (
        <p className="intro">{t('instance-address-local')}</p>
      )}
      {setting.reason !== null && (
        <p className="notice">
          <Icon name="triangle-alert" />
          <span>{reasonText(setting.reason)}</span>
        </p>
      )}
    </>
  )
}

export default function SettingsNetwork({
  onSignedOut,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
}) {
  // undefined while the read is open.
  const [read, setRead] = useState<Read | undefined>(undefined)
  const live = useRef(true)
  const box = useRef<HTMLDivElement>(null)
  // Set by Read again: its button is gone while the read is open, so the focus
  // is placed when the answer lands.
  const refocus = useRef(false)

  const load = () => {
    void readSettings(onSignedOut).then((r) => {
      if (live.current && r !== null) setRead(r)
    })
  }

  useEffect(() => {
    live.current = true
    void readSettings(onSignedOut).then((r) => {
      if (live.current && r !== null) setRead(r)
    })
    return () => {
      live.current = false
    }
  }, [onSignedOut])

  useEffect(() => {
    if (read === undefined || !refocus.current) return
    refocus.current = false
    if (document.activeElement !== document.body) return
    if ('settings' in read) focusHeading()
    else box.current?.querySelector('button')?.focus()
  }, [read])

  return (
    <>
      <PageHeading text={t('settings-network-title')} />
      {read === undefined ? (
        <Loading text={t('settings-loading')} shape={<Lines n={3} />} />
      ) : 'settings' in read ? (
        <>
          <Section
            title={t('settings-web-title')}
            intro={t('settings-web-intro')}
            label={t('settings-address')}
            setting={read.settings.web}
          />
          {read.settings.gatewayInstalled ? (
            <Section
              title={t('settings-gateway-title')}
              intro={t('settings-gateway-intro')}
              label={t('settings-address')}
              setting={read.settings.gateway}
            />
          ) : (
            <>
              <h2>{t('settings-gateway-title')}</h2>
              <p className="intro">{t('settings-gateway-intro')}</p>
              <p>{t('settings-gateway-not-installed')}</p>
            </>
          )}
          <Section
            title={t('settings-instances-title')}
            intro={t('settings-instances-intro')}
            label={t('settings-port-range')}
            setting={read.settings.ports}
          />
        </>
      ) : (
        <>
          <p>
            {read.unavailable
              ? t('api-client-unavailable')
              : t('settings-failed')}
          </p>
          <div ref={box}>
            <ReadAgain
              onRead={async () => {
                refocus.current = true
                setRead(undefined)
                load()
              }}
            />
          </div>
        </>
      )}
    </>
  )
}
