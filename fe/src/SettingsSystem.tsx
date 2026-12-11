// The System page of the Settings group (#/settings/system, fe/briefs/36-settings.md,
// slice NS3b; fe/briefs/65-models-dir-save.md, slice NS6c): the node's models
// folder (`node.models-dir`), from the same GET /api/settings the Network page
// reads. On every OS but Windows the folder is the Network page's section
// (SaveSection), saved on its own through PUT /api/settings/node.models-dir;
// the section reports its unsaved changes and its sign-in dialog renews the
// session (65 NS6c.3). On Windows the read's row carries `readOnly: true`
// (65 decision 6) and the page is the read-only value of NS3b plus the
// by-hand sentence, with no control.
import { useState } from 'react'
import { isRecord } from './api.ts'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { SaveSection } from './SaveSection.tsx'
import {
  Notice,
  Row,
  settingIn,
  SettingsPage,
  type Setting,
} from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'

type System = { modelsDir: Setting }

/** `settings` read into the page's shape, null when `node.models-dir` is
 * missing or malformed (the other settings are not shown here). */
function systemIn(body: unknown): System | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const modelsDir = settingIn(body.settings['node.models-dir'])
  return modelsDir === null ? null : { modelsDir }
}

/** The 422 refusal texts of the models folder save (65 NS6c.5): the refused
 * path is the value the user is replacing, so it reads the save's text and not
 * the file's; any other key shows api-other with the key. */
function modelsDirRefusal(key: string, args: string[]): string {
  switch (key) {
    case 'node-models-dir-refused':
      return t('settings-models-dir-invalid', ...args)
    case 'node-models-dir-missing':
      return t('api-node-models-dir-missing', ...args)
    case 'node-models-dir-no-access':
      return t('api-node-models-dir-no-access', ...args)
    case 'not-on-this-os':
      return t('settings-models-dir-by-hand')
    default:
      return t('api-other', key)
  }
}

export default function SettingsSystem({
  onSignedOut,
  onRenewed,
  onDirty,
}: {
  /** Raised when the read answers 401, the session being gone, or 403, the
   * manager refusing its user. */
  onSignedOut: (reason: SignedOut) => void
  /** The section's sign-in dialog: the app's answer, false for another user
   * (65 NS6c.8). */
  onRenewed: (session: Session) => boolean
  /** The section's unsaved changes, said to the app (65 NS6c.3). */
  onDirty: (dirty: boolean) => void
}) {
  const [dirty, setDirty] = useState(false)
  // A section signed in as another user: the page reads again for the new one
  // (65 NS6c.8), the key remounting the read. The section's unsaved changes go
  // with the old page, so the flag resets here.
  const [reads, setReads] = useState(0)
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)
  const renewed = (session: Session): boolean => {
    const kept = onRenewed(session)
    if (!kept) {
      setDirty(false)
      setReads((n) => n + 1)
    }
    return kept
  }
  return (
    <SettingsPage
      key={reads}
      title={t('settings-system-title')}
      check={systemIn}
      onSignedOut={onSignedOut}
    >
      {(system) =>
        system.modelsDir.readOnly === true ? (
          <>
            <h2>{t('settings-models-dir-title')}</h2>
            <p className="intro">{t('settings-models-dir-intro')}</p>
            <Row label={t('settings-folder')} setting={system.modelsDir} />
            <Notice reason={system.modelsDir.reason} />
            <p className="intro">{t('settings-models-dir-by-hand')}</p>
          </>
        ) : (
          <SaveSection
            id="settings-models-dir"
            setting={system.modelsDir}
            title={t('settings-models-dir-title')}
            intro={t('settings-models-dir-intro')}
            label={t('settings-folder')}
            save={t('settings-models-dir-save')}
            name="node.models-dir"
            gateway={false}
            note={t('settings-models-dir-note')}
            saved={(effective) => t('settings-models-dir-saved', effective)}
            refusals={modelsDirRefusal}
            busy409={{
              key: 'node-models-dir-busy',
              text: t('api-node-models-dir-busy'),
            }}
            onSignedOut={onSignedOut}
            onRenewed={renewed}
            onDirtyChange={setDirty}
          />
        )
      }
    </SettingsPage>
  )
}
