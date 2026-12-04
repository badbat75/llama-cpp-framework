// The System page of the Settings group (#/settings/system, fe/briefs/36-settings.md,
// slice NS3b): the node's models folder, read only, from the same GET
// /api/settings the Network page reads.
import { isRecord } from './api.ts'
import {
  Notice,
  Row,
  settingIn,
  SettingsPage,
  type Setting,
} from './Settings.tsx'
import type { SignedOut } from './session.ts'
import { t } from './strings.ts'

type System = { modelsDir: Setting }

/** `settings` read into the page's shape, null when `node.models-dir` is
 * missing or malformed (the other settings are not shown here). */
function systemIn(body: unknown): System | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const modelsDir = settingIn(body.settings['node.models-dir'])
  return modelsDir === null ? null : { modelsDir }
}

export default function SettingsSystem({
  onSignedOut,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
}) {
  return (
    <SettingsPage
      title={t('settings-system-title')}
      check={systemIn}
      onSignedOut={onSignedOut}
    >
      {(system) => (
        <>
          <h2>{t('settings-models-dir-title')}</h2>
          <p className="intro">{t('settings-models-dir-intro')}</p>
          <Row label={t('settings-folder')} setting={system.modelsDir} />
          <Notice reason={system.modelsDir.reason} />
        </>
      )}
    </SettingsPage>
  )
}
