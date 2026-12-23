// The System page of the Settings group (#/settings/system, fe/briefs/36-settings.md,
// slice NS3b; fe/briefs/65-models-dir-save.md, slice NS6c): the node's models
// folder (`node.models-dir`), from the same GET /api/settings the Network page
// reads. The folder is the Network page's section (SaveSection), saved on its
// own through PUT /api/settings/node.models-dir; the section reports its
// unsaved changes and its sign-in dialog renews the session (65 NS6c.3). On
// Windows the read's row carries `windows: true` (brief 125): the texts differ
// and a refusal for the services' read access adds a command to copy. Beside
// it, when the read has the row, the session's idle limit (`web.session-idle`,
// fe/briefs/133, slice 133a).
import { Fragment, useEffect, useRef, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { call, isRecord } from './api.ts'
import { Icon } from './Icon.tsx'
import { useNames } from './names.ts'
import { modelProfileHref } from './route.ts'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { SaveSection } from './SaveSection.tsx'
import {
  defaultIs,
  settingIn,
  SettingsPage,
  type Setting,
} from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'
import { LogLink } from './WindowLink.tsx'

/** `session` is null when the read has no row (an older manager). */
type System = { modelsDir: Setting; session: Setting | null }

/** `settings` read into the page's shape, null when `node.models-dir` is
 * missing or malformed, or `web.session-idle` is there and malformed (the other
 * settings are not shown here). */
function systemIn(body: unknown): System | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const modelsDir = settingIn(body.settings['node.models-dir'])
  const idle = body.settings['web.session-idle']
  const session = idle === undefined ? null : settingIn(idle)
  if (idle !== undefined && session === null) return null
  return modelsDir === null ? null : { modelsDir, session }
}

/** The bounds of the session's idle limit, and the length above which the page
 * warns, in minutes (brief 133.3, 133.8). */
const IDLE_MIN = 15
const IDLE_MAX = 1440
const IDLE_LONG = 60

/** `text` as a number of minutes within the bounds, null when it is not one. */
function idleMinutes(text: string): number | null {
  const s = text.trim()
  const n = Number(s)
  return /^\d+$/.test(s) && n >= IDLE_MIN && n <= IDLE_MAX ? n : null
}

/** A sentence of the strings file with one or more of its placeholders shown
 * in the monospace of Value lists (65 NS6d): `template` is the key's text with
 * its `{N}` placeholders left in, recovered as Field.tsx's ElsewhereValue does
 * by filling the key with its own placeholders (`t(key, '{0}', '{1}')`), `args`
 * the values by position, `mono` the placeholder numbers that sit in a
 * `span.mono`. The copy and what a screen reader says are the template filled,
 * as `t` fills it: a span adds no characters. */
function Filled({
  template,
  args,
  mono,
}: {
  /** The key's text with its `{N}` placeholders, as the strings file holds it. */
  template: string
  /** The values, filled by position as `t` fills them. */
  args: ReactNode[]
  /** The placeholder numbers that sit in a `span.mono`. */
  mono: number[]
}) {
  const parts = template.split(/(\{\d+\})/)
  return (
    <>
      {parts.map((part, i) => {
        const ph = /^\{(\d+)\}$/.exec(part)
        if (ph === null) return <Fragment key={i}>{part}</Fragment>
        const n = Number(ph[1])
        return mono.includes(n) ? (
          <span className="mono" key={i}>
            {args[n] ?? ''}
          </span>
        ) : (
          <Fragment key={i}>{args[n] ?? ''}</Fragment>
        )
      })}
    </>
  )
}

type OutsideRow = { id: string; name: string | null; model: string }

/** The rows of the model profile list with what the line needs. */
function outsideRowsIn(body: unknown): OutsideRow[] {
  if (!Array.isArray(body)) return []
  return body.flatMap((row) =>
    isRecord(row) && typeof row.id === 'string' && typeof row.model === 'string'
      ? [
          {
            id: row.id,
            name: typeof row.name === 'string' ? row.name || null : null,
            model: row.model,
          },
        ]
      : [],
  )
}

/** The model profiles whose model file is outside the folder in use (brief
 * 123a): the list is read once, and nothing shows while it is read, when it
 * failed or when the folder is not known. */
function OutsideLine({
  folder,
  windows,
}: {
  folder: string | null
  windows: boolean
}) {
  const [rows, setRows] = useState<OutsideRow[]>([])
  const names = useNames()
  useEffect(() => {
    let live = true
    call('/api/profiles/model').then(
      (reply) => {
        if (live && reply.ok) setRows(outsideRowsIn(reply.body))
      },
      () => {},
    )
    return () => {
      live = false
    }
  }, [])
  if (folder === null) return null
  // Windows paths take either slash, in either case (125 MW125.11).
  const plain = (s: string) =>
    windows ? s.replace(/\//g, '\\').toLowerCase() : s
  const inside = windows
    ? `${plain(folder).replace(/\\+$/, '')}\\`
    : `${folder.replace(/\/+$/, '')}/`
  const full = (model: string) =>
    windows ? /^[A-Za-z]:[\\/]/.test(model) : model.startsWith('/')
  const outside = rows.filter(
    ({ model }) => full(model) && !plain(model).startsWith(inside),
  )
  if (outside.length === 0) return null
  const path = <span className="mono">{folder}</span>
  const links = outside.map((row, i) => (
    <Fragment key={row.id}>
      {i > 0 && ', '}
      <a href={modelProfileHref(row.id)}>
        {row.name ?? names.nameOf('model', row.id) ?? t('name-unread')}
      </a>
    </Fragment>
  ))
  return (
    <p className="intro" id="settings-models-dir-outside">
      {outside.length === 1 ? (
        <Filled
          template={t('settings-models-dir-outside-one', '{0}', '{1}')}
          args={[path, links]}
          mono={[]}
        />
      ) : (
        <Filled
          template={t('settings-models-dir-outside', '{0}', '{1}', '{2}')}
          args={[String(outside.length), path, links]}
          mono={[]}
        />
      )}
    </p>
  )
}

/** The 422 refusal texts of the models folder save (65 NS6c.5, 125 MW125.5):
 * the refused path is the value the user is replacing, so it reads the save's
 * text and not the file's; any other key shows api-other with the key. The
 * paths of the access, locality and link refusals are in a `span.mono`. */
function modelsDirRefusal(
  windows: boolean,
  key: string,
  args: string[],
): ReactNode {
  const paths = (template: string, mono: number[]) => (
    <Filled template={template} args={args} mono={mono} />
  )
  switch (key) {
    case 'node-models-dir-refused':
      return windows
        ? t('settings-models-dir-invalid-windows', ...args)
        : t('settings-models-dir-invalid', ...args)
    case 'node-models-dir-missing':
      return windows
        ? t('api-node-models-dir-missing-windows', ...args)
        : t('api-node-models-dir-missing', ...args)
    case 'node-models-dir-no-access':
      return paths(t('api-node-models-dir-no-access', '{0}', '{1}'), [0])
    case 'node-models-dir-not-local':
      return paths(t('api-node-models-dir-not-local', '{0}'), [0])
    case 'node-models-dir-link':
      return paths(t('api-node-models-dir-link', '{0}', '{1}'), [0, 1])
    case 'node-models-dir-services-no-read':
      return paths(t('api-node-models-dir-services-no-read', '{0}'), [0])
    default:
      return t('api-other', key)
  }
}

/** The command that gives the services read access to `folder`, with its Copy
 * button (125 MW125.6 to MW125.8). */
function GrantCommand({ folder }: { folder: string }) {
  const [status, setStatus] = useState('')
  const code = useRef<HTMLElement>(null)
  const epoch = useRef(0)
  // A backslash before the closing quote would escape it; a drive's root is
  // written `X:\.`, as the manager's own text does.
  const bare = folder.replace(/[\\/]+$/, '')
  const quoted = /^[A-Za-z]:$/.test(bare) ? `"${bare}\\."` : `"${bare}"`
  const command = t('settings-models-dir-grant-command', quoted)

  /** "Copy a value" (fe/DESIGN.md 5.2): the clipboard, else the text selected.
   * An answer that arrives after a later press sets nothing. */
  const copy = () => {
    const press = (epoch.current += 1)
    flushSync(() => setStatus(''))
    const done = (ok: boolean) => {
      if (press !== epoch.current) return
      if (ok) {
        setStatus(t('page-copied'))
        return
      }
      const el = code.current
      if (el !== null) {
        const range = document.createRange()
        range.selectNodeContents(el)
        const selection = window.getSelection()
        selection?.removeAllRanges()
        selection?.addRange(range)
      }
      setStatus(t('settings-models-dir-grant-selected'))
    }
    // With no clipboard the answer comes a turn later too, so the emptied
    // status is there before it says so again.
    const write =
      navigator.clipboard?.writeText(command) ?? Promise.reject(new Error())
    write.then(
      () => done(true),
      () => done(false),
    )
  }

  return (
    <>
      {/* `intro` for the sheet's wrapping of a command (`.intro code`). */}
      <div className="intro models-dir-grant">
        <code id="settings-models-dir-grant" ref={code}>
          {command}
        </code>
        <button type="button" className="ot-add" onClick={copy}>
          <Icon name="copy" />
          <span className="visually-hidden">
            {t('settings-models-dir-grant-copy')}
          </span>
        </button>
      </div>
      <p role="status" id="settings-models-dir-grant-status">
        {status}
      </p>
    </>
  )
}

/** The session's idle limit (brief 133, slice 133a). */
function SessionTimeout({
  setting,
  onSignedOut,
  onRenewed,
  onDirtyChange,
}: {
  setting: Setting
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  onDirtyChange: (dirty: boolean) => void
}) {
  return (
    <SaveSection
      id="settings-session"
      setting={setting}
      title={t('settings-session-title')}
      intro={t('settings-session-intro')}
      label={t('settings-session-label')}
      hint={t('settings-session-hint')}
      unit="min"
      box={defaultIs(setting.default ?? '', 'min')}
      check={(value) =>
        idleMinutes(value) === null
          ? t('field-error-number', `${IDLE_MIN}`, `${IDLE_MAX}`)
          : null
      }
      warning={(text) =>
        (idleMinutes(text) ?? 0) > IDLE_LONG ? t('settings-session-long') : null
      }
      save={t('settings-session-save')}
      name="web.session-idle"
      saved={(effective) => t('settings-session-saved', effective)}
      refusals={(key, args) =>
        key === 'session-idle-invalid'
          ? t('api-session-idle-invalid', ...args)
          : t('api-other', key)
      }
      onSignedOut={onSignedOut}
      onRenewed={onRenewed}
      onDirtyChange={onDirtyChange}
    />
  )
}

/** The manager's and the web service's logs (brief 129, LW129.7). */
function Logs() {
  return (
    <section>
      <h2>{t('settings-logs-title')}</h2>
      <p className="intro">{t('logs-intro')}</p>
      <ul className="logs-list">
        <li>
          <LogLink log="manager" words={t('settings-logs-manager')} />
        </li>
        <li>
          <LogLink log="web" words={t('settings-logs-web')} />
        </li>
      </ul>
    </section>
  )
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
  /** The sections' unsaved changes, said to the app (65 NS6c.3). */
  onDirty: (dirty: boolean) => void
}) {
  const [folderDirty, setFolderDirty] = useState(false)
  const [sessionDirty, setSessionDirty] = useState(false)
  // One guard for the two sections (brief 133.9).
  const dirty = folderDirty || sessionDirty
  // A section signed in as another user: the page reads again for the new one
  // (65 NS6c.8), the key remounting the read. The sections' unsaved changes go
  // with the old page, so the flags reset here.
  const [reads, setReads] = useState(0)
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)
  const renewed = (session: Session): boolean => {
    const kept = onRenewed(session)
    if (!kept) {
      setFolderDirty(false)
      setSessionDirty(false)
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
      after={<Logs />}
    >
      {(system) => {
        const windows = system.modelsDir.windows === true
        return (
          <>
            <SaveSection
              id="settings-models-dir"
              setting={system.modelsDir}
              title={t('settings-models-dir-title')}
              intro={
                windows
                  ? t('settings-models-dir-intro-windows')
                  : t('settings-models-dir-intro')
              }
              label={t('settings-folder')}
              save={t('settings-models-dir-save')}
              name="node.models-dir"
              note={
                windows
                  ? t('settings-models-dir-note-windows')
                  : t('settings-models-dir-note')
              }
              saved={(effective) => (
                <Filled
                  template={
                    windows
                      ? t('settings-models-dir-saved-windows', '{0}')
                      : t('settings-models-dir-saved', '{0}')
                  }
                  args={[effective]}
                  mono={[0]}
                />
              )}
              refusals={(key, args) => modelsDirRefusal(windows, key, args)}
              afterError={(key, args) =>
                key === 'node-models-dir-services-no-read' ? (
                  <GrantCommand folder={args[0] ?? ''} />
                ) : null
              }
              busy409={{
                key: 'node-models-dir-busy',
                // A new tab: the typed folder is unsaved and the page stays
                // (brief 123a).
                text: (
                  <Filled
                    template={t('api-node-models-dir-busy', '{0}')}
                    args={[
                      <a
                        href="#/profiles/model"
                        target="_blank"
                        rel="noopener noreferrer"
                      >
                        {t('nav-model-profiles')}
                      </a>,
                    ]}
                    mono={[]}
                  />
                ),
              }}
              below={(effective) => (
                <OutsideLine folder={effective} windows={windows} />
              )}
              onSignedOut={onSignedOut}
              onRenewed={renewed}
              onDirtyChange={setFolderDirty}
            />
            {system.session !== null && (
              <SessionTimeout
                setting={system.session}
                onSignedOut={onSignedOut}
                onRenewed={renewed}
                onDirtyChange={setSessionDirty}
              />
            )}
          </>
        )
      }}
    </SettingsPage>
  )
}
