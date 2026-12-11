// The Web UI section of the Network page (fe/briefs/66-bind-choice.md, slice
// 66b): the Bind choice and the Port field of the web UI's address, saved on
// its own through PUT /api/settings/web.listen with the object the bff takes
// for a Bind choice ({value: {bind, port}, expected: revision}). Every save
// asks first (brief 57 WA.2, 66b BW.2): the button opens the question group
// that names the port and the choice and the warnings that apply, and Move on
// the group sends. The 200 that moved the web UI hands the page to the app
// (57 WA.7) with the way back: the saved bind and port as a command. A 422
// refusal lands under the field its key names (the one table of 66a's section,
// 66b BW.6), a 409 rebases the section on the fresh line with the clash line
// and its Use this value, and a 204 changed nothing (BW.5).
import { useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked, type Reply } from './api.ts'
import {
  BindChoice,
  bindFieldsOf,
  canonicalBind,
  choiceWords,
  listedRows,
  pendingRows,
  publicAddresses,
  type BindInterface,
  type BindMode,
} from './BindChoice.tsx'
import { CommandText } from './CommandText.tsx'
import { GroupField } from './Field.tsx'
import {
  bindWords,
  initialMode,
  names,
  reasonOf,
  refusal422,
  refusalMark,
  type Saved,
} from './GatewayBindSection.tsx'
import { Icon } from './Icon.tsx'
import { loopback, Notice } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

const SETTING = 'web.listen'

/** The web UI row of a read: null when the body is not one. The write's own
 * body is read on the 200 only (its url); the 204 reads the settings again. */
function readBack(body: unknown): Saved | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const fields = bindFieldsOf(body.settings[SETTING])
  return {
    bind: fields.bind,
    port: fields.port,
    revision: fields.revision,
    reason: reasonOf(body.settings[SETTING]),
    legacy: fields.legacy,
  }
}

/** The section's alert after a failure with no field or a 409: `signIn` adds
 * the Sign in button, `error` the error colour (the rebased words are no
 * error), as the gateway section's (55 NS4c.8). */
type SectionAlert = { text: string; signIn: boolean; error: boolean }

/** The way back the Moved panel names: the command's template and its
 * arguments. The saved row's: the earlier literal while the file holds none
 * (66b BW.4), else the bind as one shell word and the port; null when the row
 * holds neither, and the panel shows no way back. */
export type MovedCommand = { template: string; args: string[] }

/** The bind as one shell word for the way back (66b review2): the list
 * separator `, ` becomes `,`, and a bind still holding a space (a Windows
 * interface name, "Ethernet 2") is single-quoted whole. */
function shellWord(bind: string): string {
  const joined = bind.split(', ').join(',')
  return joined.includes(' ') ? `'${joined}'` : joined
}

function commandOf(saved: Saved): MovedCommand | null {
  if (saved.legacy !== null)
    return { template: t('settings-web-moved-command'), args: [saved.legacy] }
  if (saved.bind === null) return null
  return {
    template: t('settings-web-moved-bind-command'),
    args: [shellWord(saved.bind), String(saved.port ?? '')],
  }
}

/** True of the page's own host (`location.hostname`) when it is the machine
 * itself: a loopback address, `localhost`, a `*.localhost` name, or an
 * IPv4-mapped loopback address as the browser brackets it (LO4). The shared
 * `loopback` helper stays for the file's `ip:port` values. */
function pageHostIsLoopback(page: string): boolean {
  if (loopback(`${page}:0`)) return true
  const bare = page.replace(/^\[|\]$/g, '')
  if (bare === 'localhost' || bare.endsWith('.localhost')) return true
  const mapped = /^::ffff:(.+)$/.exec(bare)
  return (
    mapped !== null &&
    (/^127(\.\d{1,3}){3}$/.test(mapped[1]) ||
      /^7f[\da-f]{2}:[\da-f]{1,4}$/.test(mapped[1]))
  )
}

export function WebBindSection({
  saved: initial,
  interfaces,
  rereadInterfaces,
  othersDirty,
  onSignedOut,
  onRenewed,
  onDirtyChange,
  onMoved,
}: {
  /** The read's row: the saved bind, port and revision. */
  saved: Saved
  /** The page's interface read: its state and its list (2.3). */
  interfaces: { read: 'pending' | 'ok' | 'failed'; list: BindInterface[] }
  /** The page reads the interfaces again (2.3, BC.10). */
  rereadInterfaces: () => void
  /** The other sections' unsaved changes, the group's warning names (57 WA.4,
   * 66b BW.3): it follows them live while the group is open. */
  othersDirty: boolean
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  onDirtyChange: (dirty: boolean) => void
  /** The 200 that moved the web UI (brief 57 WA.7, 66b BW.4): the app shows
   * the moved panel with the answer's url and the way back, and takes the
   * page. */
  onMoved?: (url: string | null, command: MovedCommand | null) => void
}) {
  const id = 'settings-web'
  const [saved, setSaved] = useState<Saved>(initial)
  const [mode, setMode] = useState<BindMode>(() => initialMode(initial.bind))
  const [checked, setChecked] = useState<string[]>(() => names(initial.bind))
  const [portText, setPortText] = useState(() =>
    initial.port === null ? '' : String(initial.port),
  )
  // The error under the field and the control it marks (2.2, BW.6).
  const [error, setError] = useState<{
    text: string
    area: 'bind' | 'port'
    invalid: string
  } | null>(null)
  // The question group is open (BW.2): Move sends, Cancel or Escape closes it
  // and returns the focus to Move web UI….
  const [askOpen, setAskOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<SectionAlert | null>(null)
  // The fresh line of a 409 (BW.6), shown while the section is dirty.
  const [clash, setClash] = useState<{
    bind: string | null
    port: number | null
  } | null>(null)
  const ask = useSignInDialog(`${id}-sign-in`)
  // A "Read the interfaces again" click waits for the answer to land the focus
  // on the first enabled checkbox (BC.11).
  const refocus = useRef(false)
  // A re-read of the interfaces runs (66a review BC.11): the page's read state
  // says pending for the arrival read too, so the section tells the re-read
  // from it and the Read again button stays mounted and focused while its read
  // runs. The flag drops when the re-read answers, whatever it answers; the
  // render-phase adjustment reads the read's state, the page writing no flag
  // of its own.
  const [rereading, setRereading] = useState(false)
  const [prevRead, setPrevRead] = useState(interfaces.read)
  if (prevRead !== interfaces.read) {
    setPrevRead(interfaces.read)
    if (rereading && prevRead === 'pending') setRereading(false)
  }

  const list = interfaces.read === 'ok' ? interfaces.list : null
  const canonical = canonicalBind(mode, checked, list)
  const dirty =
    canonical !== (saved.bind ?? '') || portText !== String(saved.port ?? '')
  useEffect(() => {
    onDirtyChange(dirty)
  }, [dirty, onDirtyChange])

  // The rows of the list for the state the read is in (2.3): a pending or
  // failed read keeps the saved and the ticked names with no line, so the rows
  // stay mounted over it and a refusal's marked box keeps the focus (66a review
  // BC.10, BC.11).
  const savedNames = names(saved.bind)
  const rows =
    interfaces.read === 'ok'
      ? listedRows(interfaces.list, savedNames)
      : pendingRows(savedNames, checked)

  // After a "Read again" the answer lands the focus on the first enabled
  // checkbox, the All radio when none is (BC.11, 2.3).
  useEffect(() => {
    if (interfaces.read !== 'ok' || !refocus.current) return
    refocus.current = false
    // The first row is the localhost row at index 0 in every read state (2.3);
    // the ids take the index, not the name (brief 66 review D2).
    const target = mode === 'all' ? `${id}-mode-all` : `${id}-box-0`
    document.getElementById(target)?.focus()
  }, [interfaces.read, interfaces.list, id, mode, rows, checked])

  /** An edit of the choice or the port: the field error goes, an edit that
   * makes the section clean silently drops an alert that has no button (55
   * NS4c.8) and the clash line (NS4c.9), and an open question group closes
   * silently while no write runs (BW.2). Another section's edit moves only the
   * group's unsaved warning, which is read at every render. */
  const edit = (next: {
    mode?: BindMode
    checked?: string[]
    port?: string
  }) => {
    setError(null)
    const nextMode = next.mode ?? mode
    const nextChecked = next.checked ?? checked
    const nextPort = next.port ?? portText
    const clean =
      canonicalBind(nextMode, nextChecked, list) === (saved.bind ?? '') &&
      nextPort === String(saved.port ?? '')
    if (clean) {
      setAlert((a) => (a !== null && !a.signIn ? null : a))
      setClash(null)
    }
    if (askOpen && !busy) setAskOpen(false)
  }

  const onMode = (next: BindMode) => {
    edit({ mode: next })
    setMode(next)
  }

  const onToggle = (name: string, on: boolean) => {
    const next = on ? [...checked, name] : checked.filter((one) => one !== name)
    edit({ checked: next })
    setChecked(next)
  }

  const onPort = (text: string) => {
    edit({ port: text })
    setPortText(text)
  }

  /** The element a marked control is: `all` the All radio, `port` the port
   * input, any other name the row's checkbox, looked up by name in the rows
   * (the ids take the row's index, brief 66 review D2). */
  const markEl = (invalid: string): HTMLElement | null => {
    if (invalid === 'all') return document.getElementById(`${id}-mode-all`)
    if (invalid === 'port') return document.getElementById(`${id}-port-control`)
    const index = rows.findIndex((one) => one.name === invalid)
    return index === -1 ? null : document.getElementById(`${id}-box-${index}`)
  }

  /** A failure with no field: the focus rests on the section's Save button and
   * the button is scrolled into view (66b review2, 66e, 66b-r3.3). */
  const focusSave = () => {
    const save = document.getElementById(`${id}-save`)
    save?.focus()
    save?.scrollIntoView?.({ block: 'nearest' })
  }

  /** A best-effort read after a write that may have landed: the fresh row's
   * bind, port and revision become the base (55 NS4c.8's read again). */
  const rereadSaved = async () => {
    try {
      const read = await call('/api/settings')
      if (read.ok) {
        const fresh = readBack(read.body)
        if (fresh !== null) setSaved(fresh)
      }
    } catch {
      // The base stays as it is.
    }
  }

  /** One failure of the write (BW.6): the 422 refusal under the field its key
   * names, the 409 rebase on the fresh line, or the section's alert. */
  const fail = async (reply: Reply, port: number) => {
    if (reply.status === 401) {
      setAlert({ text: t('session-ended-retry'), signIn: true, error: true })
      // The failure has no field: the focus rests on the section's Save
      // button (66b review2).
      document.getElementById(`${id}-save`)?.focus()
      setBusy(false)
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (reply.status === 409) {
      setStatus(t('save-rebasing'))
      let fresh: Saved | null = null
      try {
        const read = await call('/api/settings')
        if (read.ok) fresh = readBack(read.body)
      } catch {
        fresh = null
      }
      if (fresh === null) {
        setAlert({
          text: t('settings-rebase-failed'),
          signIn: false,
          error: true,
        })
        setBusy(false)
        return
      }
      setSaved(fresh)
      if (
        canonical === (fresh.bind ?? '') &&
        String(port) === String(fresh.port ?? '')
      ) {
        // The section already holds the fresh value: nothing left to save
        // (55 NS4c.9's clean line).
        setClash(null)
        setStatus(t('settings-rebased-clean'))
      } else {
        setClash({ bind: fresh.bind, port: fresh.port })
        flushSync(() => {
          setAlert({
            text: t('settings-rebased'),
            signIn: false,
            error: false,
          })
          setStatus('')
        })
        // The words are in the DOM before the focus lands on the choice's
        // first control.
        document.getElementById(`${id}-mode-all`)?.focus()
      }
      setBusy(false)
      return
    }
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    const args = refusal?.args ?? []
    if (reply.status === 422) {
      const next = refusal422(key, args, port)
      if (next.area === 'bind')
        // The bind refusals mark the ticked box the refusal names when the
        // save ticked it (66b BW.6), else the ticked box the save added or the
        // first ticked box, the All radio under All interfaces (BC.10).
        next.invalid = refusalMark(args, mode, rows, checked, savedNames)
      // The words are in the DOM and the control marked before the focus
      // lands (55 NS4c.7).
      flushSync(() => setError(next))
      markEl(next.invalid)?.focus()
      if (next.area === 'bind') {
        // Then the list is read again (BC.10): the focus lands first, and the
        // rows stay mounted over the re-read, so the marked box keeps it
        // (66a review BC.10).
        rereadInterfaces()
      }
      setBusy(false)
      return
    }
    let text: string
    let reread = false
    switch (key) {
      case 'client-unavailable':
        text = t('api-client-unavailable')
        break
      case 'client-timeout':
        // The write may have landed: the section reads again (55 NS4c.8).
        text = t('write-timeout')
        reread = true
        break
      default:
        // The web UI's write carries no restart of its own: the request
        // failed, the base stays (66b BW.6).
        text = t('request-failed')
    }
    setAlert({ text, signIn: false, error: true })
    // The group is closed and the failure has no field: the focus rests on the
    // section's Save button, scrolled into view (66b review2, 66e, 66b-r3.3).
    focusSave()
    if (reread) await rereadSaved()
    setBusy(false)
  }

  /** A sign-in in the alert's dialog: the page stays only for the same user;
   * the alert goes and the focus returns to the Move web UI… (55 NS4c.8). */
  const signedIn = (session: Session) => {
    if (!onRenewed(session)) return
    setAlert(null)
    ask.close(`${id}-save`)
  }

  /** The one PUT (BW.4), then the answer: the group closed before the outcome
   * renders. A 200 moved the web UI and hands the page to the app; a 204
   * changed nothing and the section reads once more (BW.5). */
  const submit = async () => {
    if (busy) return
    const port = Number(portText.trim())
    setBusy(true)
    setStatus(t('settings-web-moving'))
    let reply
    try {
      reply = await call(`/api/settings/${SETTING}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({
          value: { bind: canonical, port },
          expected: saved.revision,
        }),
      })
    } catch {
      // A network failure or the time limit (55 NS4c.8). The failure has no
      // field: the focus rests on the section's Save button, scrolled into
      // view (66b review2, 66e, 66b-r3.3).
      flushSync(() => setAskOpen(false))
      setBusy(false)
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false, error: true })
      focusSave()
      return
    }
    flushSync(() => setAskOpen(false))
    if (!reply.ok) {
      setStatus('')
      await fail(reply, port)
      return
    }
    setClash(null)
    if (reply.status === 200) {
      // The web UI moved: the app shows the moved panel with the answer's url
      // and the way back from the saved row, and takes the page (WA.7).
      const body = reply.body
      const answered =
        isRecord(body) && typeof body.url === 'string' ? body.url : null
      onMoved?.(answered, commandOf(saved))
      setBusy(false)
      return
    }
    // A 204 changed nothing (BW.5, defensive): the sent value becomes the base
    // with the fresh revision, the section turns clean, and the status reads
    // the fresh row.
    let fresh: Saved | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body)
    } catch {
      fresh = null
    }
    if (fresh === null) {
      setSaved((prev) => ({ ...prev, bind: canonical, port }))
      setStatus(t('save-saved'))
    } else {
      setSaved({
        bind: canonical,
        port,
        revision: fresh.revision,
        reason: fresh.reason,
        legacy: fresh.legacy,
      })
      setStatus(
        t(
          'settings-web-bind-unchanged',
          String(fresh.port ?? port),
          bindWords(fresh.bind),
        ),
      )
    }
    setBusy(false)
    document.getElementById(`${id}-save`)?.focus()
  }

  /** Move web UI… on a dirty section (BW.2): the page's checks in order, first
   * failure winning, then the question group, which every save opens. */
  const save = () => {
    if (busy || !dirty || askOpen) return
    if (mode === 'none') {
      const next = {
        text: t('bind-error-choose'),
        area: 'bind' as const,
        invalid: 'all',
      }
      flushSync(() => setError(next))
      markEl('all')?.focus()
      return
    }
    if (mode === 'only' && checked.length === 0) {
      const next = {
        text: t('bind-error-none'),
        area: 'bind' as const,
        invalid: 'localhost',
      }
      flushSync(() => setError(next))
      markEl('localhost')?.focus()
      return
    }
    const trimmed = portText.trim()
    if (trimmed === '') {
      const next = {
        text: t('field-error-required'),
        area: 'port' as const,
        invalid: 'port',
      }
      flushSync(() => setError(next))
      markEl('port')?.focus()
      return
    }
    const port = Number(trimmed)
    if (
      !/^\d+$/.test(trimmed) ||
      !Number.isInteger(port) ||
      port < 1 ||
      port > 65535
    ) {
      const next = {
        text: t('field-error-port'),
        area: 'port' as const,
        invalid: 'port',
      }
      flushSync(() => setError(next))
      markEl('port')?.focus()
      return
    }
    setError(null)
    setAlert(null)
    setAskOpen(true)
  }

  /** Cancel or Escape on the open question: it closes and the focus returns to
   * Move web UI… (BW.2). A write in flight keeps it (WA.5). */
  const closeAsk = () => {
    if (busy) return
    flushSync(() => setAskOpen(false))
    document.getElementById(`${id}-save`)?.focus()
  }

  /** "Use this value" on the clash line (BW.6, 55 NS4c.9): the choice and the
   * port take the fresh row, the line and the alert go, the focus on the Port
   * input. */
  const takeClash = () => {
    const next = clash
    if (next === null) return
    flushSync(() => {
      setMode(initialMode(next.bind))
      setChecked(names(next.bind))
      setPortText(next.port === null ? '' : String(next.port))
      setClash(null)
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
    document.getElementById(`${id}-port-control`)?.focus()
  }

  const readAgain = () => {
    // The button is aria-disabled while its read runs; a second click lands
    // nowhere (as the Move's busy guard, BC.11's focus waits for one answer).
    if (rereading) return
    refocus.current = true
    setRereading(true)
    rereadInterfaces()
  }

  // The question's warnings, read at every render: the group closes on an
  // edit, so only the selection and the other sections' dirtiness move under
  // an open group, and the unsaved warning must follow it live (57 WA.4,
  // 66b BW.3). The local and the network warnings derive from the saved row:
  // the local one says what the browser's own move costs, the network one what
  // the saved localhost-only choice gives up.
  const pubs =
    askOpen && interfaces.read === 'ok'
      ? publicAddresses(mode, checked, interfaces.list)
      : []
  const words = choiceWords(mode, checked, list)
  const pageIsLoop = pageHostIsLoopback(window.location.hostname)
  const local =
    askOpen && !pageIsLoop && canonical === 'localhost'
      ? commandOf(saved)
      : null
  const network =
    askOpen &&
    saved.bind === 'localhost' &&
    canonical !== 'localhost' &&
    pubs.length === 0
      ? words
      : null
  const unsaved = askOpen && othersDirty ? t('settings-web-move-unsaved') : null
  const shown = [
    pubs.length > 0 ? `${id}-confirm-public` : null,
    local !== null ? `${id}-confirm-local` : null,
    network !== null ? `${id}-confirm-network` : null,
    unsaved !== null ? `${id}-confirm-unsaved` : null,
  ].filter((one) => one !== null)

  return (
    <>
      <h2>{t('settings-web-title')}</h2>
      <p className="intro">{t('settings-web-intro')}</p>
      <BindChoice
        id={id}
        rows={rows}
        read={interfaces.read}
        rereading={rereading}
        mode={mode}
        checked={checked}
        error={error?.area === 'bind' ? error.text : null}
        invalid={error?.area === 'bind' ? error.invalid : null}
        topNotice={
          saved.legacy !== null && (
            // The earlier literal the file still holds (66b BW.7): the
            // Notice names it with the file until a save converts the row,
            // above the radios inside the field (brief 66, 2.4). Its id is
            // the fieldset's description while it shows (66e, 66b-r3.2).
            <p className="notice" id={`${id}-legacy`}>
              <Icon name="triangle-alert" />
              <span>{t('settings-bind-legacy', 'bff.ini', saved.legacy)}</span>
            </p>
          )
        }
        topNoticeId={saved.legacy !== null ? `${id}-legacy` : undefined}
        notice={<Notice reason={saved.reason} />}
        onMode={onMode}
        onToggle={onToggle}
        onReadAgain={readAgain}
      />
      <GroupField
        id={`${id}-port`}
        label={t('settings-port')}
        error={error?.area === 'port' ? error.text : undefined}
        errorAlert
        after={
          <>
            {clash !== null && dirty && (
              <>
                <p className="field-elsewhere" id={`${id}-elsewhere`}>
                  {clash.bind === null || clash.port === null
                    ? t('field-changed-elsewhere-unset')
                    : t(
                        'field-changed-elsewhere',
                        t(
                          'bind-clash-value',
                          String(clash.port),
                          bindWords(clash.bind),
                        ),
                      )}
                </p>
                <button
                  type="button"
                  className="secondary field-elsewhere-use"
                  onClick={takeClash}
                >
                  {t('field-use-elsewhere')}
                </button>
              </>
            )}
            <button
              id={`${id}-save`}
              type="button"
              className="secondary section-save"
              aria-disabled={busy || !dirty ? 'true' : undefined}
              onClick={save}
            >
              {t('settings-web-save')}
            </button>
            {askOpen && (
              <WebAsk
                id={id}
                question={t(
                  'settings-web-move-bind-question',
                  portText.trim(),
                  words,
                )}
                pubs={pubs}
                local={local}
                network={network}
                unsaved={unsaved}
                describedBy={shown}
                busy={busy}
                onMove={() => void submit()}
                onCancel={closeAsk}
              />
            )}
            <p role="status">{status}</p>
            {alert !== null && (
              <p
                role="alert"
                className={alert.error ? 'save-alert' : undefined}
              >
                {alert.text}
              </p>
            )}
            {alert?.signIn === true && (
              <button
                id={`${id}-sign-in`}
                type="button"
                className="secondary"
                onClick={ask.open}
              >
                {t('session-sign-in')}
              </button>
            )}
          </>
        }
      >
        <input
          id={`${id}-port-control`}
          type="text"
          className="number"
          inputMode="numeric"
          value={portText}
          aria-labelledby={`${id}-port-label`}
          aria-invalid={error?.area === 'port' ? 'true' : undefined}
          aria-describedby={
            [
              ...(error?.area === 'port' ? [`${id}-port-error`] : []),
              ...(clash !== null && dirty ? [`${id}-elsewhere`] : []),
            ].join(' ') || undefined
          }
          onChange={(e) => onPort(e.target.value)}
        />
      </GroupField>
      {ask.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => ask.close()} />
      )}
    </>
  )
}

/** The question group (brief 57 WA.2, 66b BW.2): the question that names the
 * port and the choice, the warnings that apply, then Move and Cancel in the
 * row of the app's `.confirm-group` component, Cancel focused on mount (the
 * verb one Tab away), Escape closing it. The group is named by its question
 * and described by the warnings shown. */
function WebAsk({
  id,
  question,
  pubs,
  local,
  network,
  unsaved,
  describedBy,
  busy,
  onMove,
  onCancel,
}: {
  /** The section's id: the group's ids derive from it. */
  id: string
  question: string
  /** The public addresses the choice holds (BW.3). */
  pubs: string[]
  /** The way back the local warning names, null when it does not apply or the
   * saved row holds no command. */
  local: MovedCommand | null
  network: string | null
  unsaved: string | null
  /** The warnings' ids, the group's `aria-describedby`. */
  describedBy: string[]
  /** The write runs: both buttons go inactive and Escape is inert (WA.5). */
  busy: boolean
  onMove: () => void
  onCancel: () => void
}) {
  // The focus moves to Cancel, the verb is one Tab away (57 WA.2).
  useEffect(() => {
    document.getElementById(`${id}-confirm-cancel`)?.focus()
  }, [id])
  return (
    <div
      id={`${id}-confirm`}
      className="confirm-group"
      role="group"
      aria-labelledby={`${id}-confirm-question`}
      aria-describedby={
        describedBy.length === 0 ? undefined : describedBy.join(' ')
      }
      onKeyDown={(e) => {
        if (e.key === 'Escape') onCancel()
      }}
    >
      <p id={`${id}-confirm-question`}>{question}</p>
      {pubs.length > 0 && (
        <p id={`${id}-confirm-public`} className="notice">
          <Icon name="triangle-alert" />
          <span>{t('bind-public-web', pubs.join(', '))}</span>
        </p>
      )}
      {local !== null && (
        <p id={`${id}-confirm-local`} className="notice">
          <Icon name="triangle-alert" />
          <span>{t('settings-web-move-local', t('bind-localhost'))}</span>{' '}
          <code className="mono">
            <CommandText template={local.template} arg={local.args} />
          </code>
        </p>
      )}
      {network !== null && (
        <p id={`${id}-confirm-network`} className="notice">
          <Icon name="triangle-alert" />
          <span>{t('settings-web-move-bind-network', network)}</span>
        </p>
      )}
      {unsaved !== null && (
        <p id={`${id}-confirm-unsaved`} className="notice">
          <Icon name="triangle-alert" />
          <span>{unsaved}</span>
        </p>
      )}
      <div className="save-actions">
        <button
          id={`${id}-move`}
          type="button"
          className="primary"
          aria-disabled={busy || undefined}
          onClick={onMove}
        >
          {t('settings-web-move-confirm')}
        </button>
        <button
          id={`${id}-confirm-cancel`}
          type="button"
          className="secondary"
          aria-disabled={busy || undefined}
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
    </div>
  )
}
