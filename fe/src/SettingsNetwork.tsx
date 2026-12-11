// The Network page of the Settings group (#/settings/network, fe/briefs/36-settings.md,
// slice NS3; fe/briefs/55-network-saves.md, slice NS4c;
// fe/briefs/57-web-address-save.md, slice NS5d;
// fe/briefs/62-gateway-menu-entry.md, slice GE): the web UI's address, the
// gateway's address and the instances' port range, each a default box field
// saved on its own through PUT /api/settings/<setting>. The gateway's section
// is in the page only when the node has one (62 GE.7). The web UI's save asks
// first (57 WA.1 to WA.6): its button opens the confirm group that names the
// url and the warnings, and the 200 that moved the web UI hands the page to
// the app (WA.7, NS5d part 2). One GET /api/settings at every arrival and at
// each Read again; after a save the section reads once more, for the value in
// use and the gateway's state. A refusal lands under the section's field, the
// other failures in the section's alert with a Sign in after a 401, and a 409
// rebases the section on the fresh line with the clash line and its Use this
// value (55 NS4c.7 to NS4c.9).
import { useState } from 'react'
import { isRecord } from './api.ts'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { SaveSection } from './SaveSection.tsx'
import { settingIn, SettingsPage, type Setting } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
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

export default function SettingsNetwork({
  onSignedOut,
  onRenewed,
  onDirty,
  onMoved,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
  /** A section's sign-in dialog: the app's answer, false for another user
   * (55 NS4c.8). */
  onRenewed: (session: Session) => boolean
  /** The sections' unsaved changes, said to the app (55 NS4c.3). */
  onDirty: (dirty: boolean) => void
  /** The 200 that moved the web UI (brief 57 WA.7, NS5d part 2): the app shows
   * the moved panel with this url (the question's when the answer has none)
   * and the way back, and takes the page. Absent: the 200 walks the 204 line. */
  onMoved?: (url: string | null, back: string | null) => void
}) {
  const [gatewayDirty, setGatewayDirty] = useState(false)
  const [rangeDirty, setRangeDirty] = useState(false)
  const [webDirty, setWebDirty] = useState(false)
  // A section signed in as another user: the page reads again for the new one
  // (55 NS4c.8), the key remounting the read. The sections' unsaved changes
  // go with the old page, so the flags reset here: a failed re-read mounts no
  // section to say its own cleanliness.
  const [reads, setReads] = useState(0)
  useWarnOnLeave(gatewayDirty || rangeDirty || webDirty)
  useDirtyReport(gatewayDirty || rangeDirty || webDirty, onDirty)
  const renewed = (session: Session): boolean => {
    const kept = onRenewed(session)
    if (!kept) {
      setGatewayDirty(false)
      setRangeDirty(false)
      setWebDirty(false)
      setReads((n) => n + 1)
    }
    return kept
  }
  return (
    <SettingsPage
      key={reads}
      title={t('settings-network-title')}
      check={settingsIn}
      onSignedOut={onSignedOut}
    >
      {(settings) => (
        <>
          <SaveSection
            id="settings-web"
            setting={settings.web}
            title={t('settings-web-title')}
            intro={t('settings-web-intro')}
            label={t('settings-address')}
            save={t('settings-web-save')}
            name="web.listen"
            gateway={false}
            web={{ onMoved, othersDirty: gatewayDirty || rangeDirty }}
            onSignedOut={onSignedOut}
            onRenewed={renewed}
            onDirtyChange={setWebDirty}
          />
          {/* The gateway's section is in the page only on a node that has one
              (62 GE.7, the menu's rule): without one the page is the web UI's
              address and the instances' port range only, a section whose only
              content is "not installed" being a dead end. */}
          {settings.gatewayInstalled && (
            <SaveSection
              id="settings-gateway"
              setting={settings.gateway}
              title={t('settings-gateway-title')}
              intro={t('settings-gateway-intro')}
              label={t('settings-address')}
              save={t('settings-gateway-save')}
              name="gateway.listen"
              gateway
              onSignedOut={onSignedOut}
              onRenewed={renewed}
              onDirtyChange={setGatewayDirty}
            />
          )}
          <SaveSection
            id="settings-range"
            setting={settings.ports}
            title={t('settings-instances-title')}
            intro={t('settings-instances-intro')}
            label={t('settings-port-range')}
            save={t('settings-range-save')}
            name="node.engine-ports"
            gateway={false}
            onSignedOut={onSignedOut}
            onRenewed={renewed}
            onDirtyChange={setRangeDirty}
          />
        </>
      )}
    </SettingsPage>
  )
}
