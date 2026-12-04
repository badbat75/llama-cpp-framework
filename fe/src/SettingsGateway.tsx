// The Gateway page of the Settings group (#/settings/gateway, fe/briefs/36-settings.md,
// slice NS3b): the OpenAI-compatible gateway's state, its start at boot, its
// source and its address, read only, from the same GET /api/settings the
// Network page reads. Nothing polls: the state is the one read at arrival.
import { isRecord } from './api.ts'
import {
  SettingDd,
  Notes,
  settingIn,
  SettingsPage,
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
      {(gateway) => (
        <>
          <p className="intro">{t('settings-gateway-page-intro')}</p>
          {gateway.installed ? (
            <>
              <dl className="assets">
                <dt>{t('settings-state')}</dt>
                <dd>
                  <StateShape state={gateway.state} />
                  {stateLabel(gateway.state)}
                </dd>
                <dt>{t('boot-label')}</dt>
                <dd>
                  {gateway.enabled
                    ? t('instances-boot-on')
                    : t('instances-boot-off')}
                </dd>
                <dt>{t('settings-source')}</dt>
                {gateway.source === 'manager' ? (
                  <dd>{t('settings-gateway-source-manager')}</dd>
                ) : (
                  <Value value={gateway.source} />
                )}
                <dt>{t('settings-address')}</dt>
                <SettingDd setting={gateway.listen} />
              </dl>
              <Notes setting={gateway.listen} />
            </>
          ) : (
            <p>{t('settings-gateway-not-installed')}</p>
          )}
        </>
      )}
    </SettingsPage>
  )
}
