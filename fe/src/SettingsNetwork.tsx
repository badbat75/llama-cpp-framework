// The Network page of the Settings group (#/settings/network, fe/briefs/36-settings.md,
// slice NS3): the web UI's address, the gateway's address and the instances'
// port range, read only, from one GET /api/settings at every arrival and at
// each Read again. The values change only by a save, so nothing polls.
import { isRecord } from './api.ts'
import {
  Notes,
  Row,
  settingIn,
  SettingsPage,
  type Setting,
} from './Settings.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'

type Settings = {
  web: Setting
  gateway: Setting
  ports: Setting
  gatewayInstalled: boolean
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
      <Notes setting={setting} />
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
  return (
    <SettingsPage
      title={t('settings-network-title')}
      check={settingsIn}
      onSignedOut={onSignedOut}
    >
      {(settings) => (
        <>
          <Section
            title={t('settings-web-title')}
            intro={t('settings-web-intro')}
            label={t('settings-address')}
            setting={settings.web}
          />
          {settings.gatewayInstalled ? (
            <Section
              title={t('settings-gateway-title')}
              intro={t('settings-gateway-intro')}
              label={t('settings-address')}
              setting={settings.gateway}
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
            setting={settings.ports}
          />
        </>
      )}
    </SettingsPage>
  )
}
