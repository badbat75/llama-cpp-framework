// The Network page of the Settings group (#/settings/network, fe/briefs/36-settings.md,
// slice NS3; fe/briefs/55-network-saves.md, slice NS4c;
// fe/briefs/57-web-address-save.md, slice NS5d;
// fe/briefs/62-gateway-menu-entry.md, slice GE): the web UI's address, the
// gateway's address and the instances' port range, each saved on its own
// through PUT /api/settings/<setting>. The web UI's and the gateway's sections
// are the Bind choice of brief 66 (slices 66a, 66b): the page reads the node's
// interfaces once at arrival and says them to both sections, which save the
// bind and the port on their own. The gateway's section is in the page only
// when the node has one (62 GE.7). The web UI's save asks first (57 WA.1 to
// WA.6, 66b BW.2): its button opens the confirm group that names the port, the
// choice and the warnings, and the 200 that moved the web UI hands the page to
// the app (WA.7, 66b BW.4). One GET /api/settings at every arrival and at
// each Read again; after a save the section reads once more, for the value in
// use and the gateway's state. A refusal lands under the section's field, the
// other failures in the section's alert with a Sign in after a 401, and a 409
// rebases the section on the fresh line with the clash line and its Use this
// value (55 NS4c.7 to NS4c.9).
import { useCallback, useEffect, useRef, useState } from 'react'
import { call, isRecord, sessionEnded, sessionRevoked } from './api.ts'
import {
  bindFieldsOf,
  interfacesIn,
  type BindFields,
  type BindInterface,
} from './BindChoice.tsx'
import { GatewayBindSection } from './GatewayBindSection.tsx'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { SaveSection } from './SaveSection.tsx'
import { settingIn, SettingsPage, type Setting } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'
import { WebBindSection, type MovedCommand } from './WebBindSection.tsx'

type Settings = {
  web: Setting
  /** The web UI row's Bind fields (brief 66 BL5s): bind, port, revision. */
  webBind: BindFields
  gateway: Setting
  /** The gateway row's Bind fields (brief 66 BL5s): bind, port, revision. */
  gatewayBind: BindFields
  ports: Setting
  gatewayInstalled: boolean
}

/** The node's interfaces as the section shows them: the read's state and its
 * list (2.3). */
type IfaceRead = { read: 'pending' | 'ok' | 'failed'; list: BindInterface[] }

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
    webBind: bindFieldsOf(body.settings['web.listen']),
    gateway,
    gatewayBind: bindFieldsOf(body.settings['gateway.listen']),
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
  /** The 200 that moved the web UI (brief 57 WA.7, 66b BW.4): the app shows
   * the moved panel with the answer's url and the way back, the saved bind and
   * port as a command, and takes the page. */
  onMoved?: (url: string | null, command: MovedCommand | null) => void
}) {
  const [gatewayDirty, setGatewayDirty] = useState(false)
  const [rangeDirty, setRangeDirty] = useState(false)
  const [webDirty, setWebDirty] = useState(false)
  // A section signed in as another user: the page reads again for the new one
  // (55 NS4c.8), the key remounting the read. The sections' unsaved changes
  // go with the old page, so the flags reset here: a failed re-read mounts no
  // section to say its own cleanliness.
  const [reads, setReads] = useState(0)
  // The node's interfaces (brief 66, 2.3): one read at every arrival, and
  // again on the section's Read the interfaces again and on a bind refusal;
  // an answer of a read another one replaced is dropped, the epoch as the
  // settings page's read has. A 401 or 403 ends the session as the settings
  // read does.
  const [iface, setIface] = useState<IfaceRead>({ read: 'pending', list: [] })
  const ifaceEpoch = useRef(0)
  // One read, answered by its epoch. It sets no state of its own before the
  // answer: the arrival read starts pending, a Read again click says so
  // before it calls (2.3), so the effect that reads at arrival writes no
  // state (react-hooks/set-state-in-effect).
  const loadInterfaces = useCallback(
    (epoch: number) => {
      void (async () => {
        let reply
        try {
          reply = await call('/api/node/interfaces')
        } catch {
          if (epoch === ifaceEpoch.current)
            setIface({ read: 'failed', list: [] })
          return
        }
        if (epoch !== ifaceEpoch.current) return
        if (sessionEnded(reply) || sessionRevoked(reply)) {
          onSignedOut(sessionRevoked(reply) ? 'revoked' : 'ended')
          return
        }
        const list = interfacesIn(reply.body)
        setIface(
          list === null ? { read: 'failed', list: [] } : { read: 'ok', list },
        )
      })()
    },
    [onSignedOut],
  )
  // Read the interfaces again (2.3): the line says reading until the answer.
  const readInterfaces = useCallback(() => {
    setIface({ read: 'pending', list: [] })
    const epoch = ++ifaceEpoch.current
    loadInterfaces(epoch)
  }, [loadInterfaces])
  useEffect(() => {
    const epoch = ++ifaceEpoch.current
    loadInterfaces(epoch)
  }, [loadInterfaces])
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
          <WebBindSection
            saved={{
              bind: settings.webBind.bind,
              port: settings.webBind.port,
              revision: settings.webBind.revision,
              reason: settings.web.reason,
              legacy: settings.webBind.legacy,
            }}
            interfaces={iface}
            rereadInterfaces={readInterfaces}
            othersDirty={gatewayDirty || rangeDirty}
            onSignedOut={onSignedOut}
            onRenewed={renewed}
            onDirtyChange={setWebDirty}
            onMoved={onMoved}
          />
          {/* The gateway's section is in the page only on a node that has one
              (62 GE.7, the menu's rule): without one the page is the web UI's
              address and the instances' port range only, a section whose only
              content is "not installed" being a dead end. */}
          {settings.gatewayInstalled && (
            <GatewayBindSection
              id="settings-gateway"
              title={t('settings-gateway-title')}
              intro={t('settings-gateway-intro')}
              file="gateway.ini"
              saved={{
                bind: settings.gatewayBind.bind,
                port: settings.gatewayBind.port,
                revision: settings.gatewayBind.revision,
                reason: settings.gateway.reason,
                legacy: settings.gatewayBind.legacy,
              }}
              interfaces={iface}
              rereadInterfaces={readInterfaces}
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
            onSignedOut={onSignedOut}
            onRenewed={renewed}
            onDirtyChange={setRangeDirty}
          />
        </>
      )}
    </SettingsPage>
  )
}
