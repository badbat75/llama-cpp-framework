// The section a settings page saves (fe/briefs/55-network-saves.md, slice
// NS4c): one setting's default box field with the Save button, the section's
// status and its alert, used by the Network page's three sections and the
// System page's models folder (fe/briefs/65-models-dir-save.md, slice NS6c).
// What the models folder's save needs and the address sections do not is
// optional, so those three render and behave as today: a note after the
// field's notes (65 decision 2), the saved sentence (65 NS6c.4), the refusal
// texts of one key set (NS6c.5) and the busy 409 that is not the clash (65
// decision 5). The Web UI's section asks first (brief 57): its button opens
// the confirm group instead of writing, and Move on the group sends (WA.2,
// WA.5).
import { useEffect, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked, type Reply } from './api.ts'
import { CommandText } from './CommandText.tsx'
import { DefaultBoxField } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { loopback, Notes, settingIn, type Setting } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** One section's row in a read after its save, with the gateway's state for
 * the gateway section (55 NS4c.6): null when the body is not one. The write's
 * own body is not read; the slice building the route may answer what it likes. */
function readBack(
  body: unknown,
  setting: string,
  gateway: boolean,
): { row: Setting; state: string | null } | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const row = settingIn(body.settings[setting])
  if (row === null) return null
  const unit = body.gateway
  const state =
    gateway && isRecord(unit) && typeof unit.state === 'string'
      ? unit.state
      : null
  return { row, state }
}

/** The Web UI section's save (brief 57, NS5d): the confirm group's warning
 * and the app's moved state. */
type WebSave = {
  /** Raised when the write answers 200, the web UI having moved: the answer's
   * `url`, or the one the question named when the answer has none, and the
   * row's effective as the page last read it, the address the user came from
   * and the way back the panel names (WA.7, the app's moved panel; NS5d
   * part 2). */
  onMoved?: (url: string | null, back: string | null) => void
  /** The other sections' unsaved changes, the group's warning names (WA.4). */
  othersDirty: boolean
}

/** `target` read as `<IPv4>:<port>` or `[<IPv6>]:<port>`, null when it is not
 * one (brief 57 section 4: the fe does not check the address, the manager
 * refuses what the fe cannot read). The host keeps its brackets, as the url
 * needs them. */
function addressParts(target: string): { host: string; port: string } | null {
  const bracketed = /^\[([^\]]+)\]:(\d+)$/.exec(target)
  if (bracketed !== null)
    return { host: `[${bracketed[1]}]`, port: bracketed[2] }
  const plain = /^([^:]+):(\d+)$/.exec(target)
  if (plain === null || !/^\d{1,3}(\.\d{1,3}){3}$/.test(plain[1])) return null
  return { host: plain[1], port: plain[2] }
}

/** The url the question names for `target` (brief 57 section 4), null when the
 * page cannot read it. `page` is the page's own host, `location.hostname`. */
function movedUrl(target: string | null, page: string): string | null {
  const parts = target === null ? null : addressParts(target)
  if (parts === null) return null
  const { host, port } = parts
  if (host === '0.0.0.0' || host === '[::]') return `http://${page}:${port}/`
  return `http://${host}:${port}/`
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

/** The local warning (brief 64, LO.9, LO2b): the sentence, which ends at
 * "move it back:", and the address the way-back command names, the row's
 * effective. The group renders the sentence in an element of its own and the
 * command after it, on a block line of its own inside the same paragraph, so
 * the text read whole is unchanged. */
type LocalWarning = { text: string; address: string }

/** The question the Web UI's group asks and the warnings that apply (brief 57
 * WA.2 to WA.4), each warning null when it does not apply. `target` is what
 * the section sends as its address (the default ticked, the text else), `page`
 * the page's own host. */
function webAsk(
  target: string | null,
  effective: string | null,
  page: string,
  othersDirty: boolean,
): {
  question: string
  local: LocalWarning | null
  network: string | null
  unsaved: string | null
} {
  const unsaved = othersDirty ? t('settings-web-move-unsaved') : null
  const parts = target === null ? null : addressParts(target)
  if (target === null || parts === null) {
    return {
      question: t('settings-web-move-question-plain'),
      local: null,
      network: null,
      unsaved,
    }
  }
  const url = movedUrl(target, page)
  const targetIsLoop = loopback(`${parts.host}:${parts.port}`)
  const pageIsLoop = pageHostIsLoopback(page)
  return {
    question:
      url === null
        ? t('settings-web-move-question-plain')
        : t('settings-web-move-question', target, url),
    local:
      !pageIsLoop && targetIsLoop
        ? {
            text: t('settings-web-move-local', target),
            address: effective ?? '',
          }
        : null,
    network:
      !targetIsLoop && loopback(effective)
        ? t('settings-web-move-network', target)
        : null,
    unsaved,
  }
}

/** The section's alert after a failure with no field (55 NS4c.8) or after a
 * 409 (NS4c.9): `signIn` adds the Sign in button, `error` the error colour
 * (the rebased words are no error). */
type SectionAlert = { text: string; signIn: boolean; error: boolean }

/** The text of a 422 refusal under the section's field (55 NS4c.7), whatever
 * `field` the reply names; a key the page has no text for shows api-other with
 * the key. The two address sections read the file's range refusal
 * api-engine-ports-invalid, the Instances' own settings-range-invalid; the two
 * port refusals are the api texts on every page (57 decision 5). */
function refusalText(
  key: string,
  args: string[],
  gateway: boolean,
  web: boolean,
): string {
  switch (key) {
    case 'node-listen-invalid':
      return t('api-node-listen-invalid', ...args)
    case 'node-port-in-engine-range':
      return t('api-node-port-in-engine-range', ...args)
    case 'node-listen-unavailable':
      return t('api-node-listen-unavailable', ...args)
    case 'bff-port-in-use':
      return t('api-bff-port-in-use')
    case 'gateway-port-in-use':
      return t('api-gateway-port-in-use')
    case 'address-in-use':
      return t('settings-port-held-instance', ...args)
    case 'gateway-not-installed':
      return t('api-gateway-not-installed')
    case 'engine-ports-invalid':
      return gateway || web
        ? t('api-engine-ports-invalid', ...args)
        : t('settings-range-invalid', ...args)
    case 'engine-ports-hold-component': {
      const [range = '', service = '', port = ''] = args
      const holder =
        service === 'private-ai-bff'
          ? t('settings-holder-bff')
          : service === 'private-ai-gateway'
            ? t('settings-holder-gateway')
            : service
      return t('api-engine-ports-hold-component', range, holder, port)
    }
    default:
      return t('api-other', key)
  }
}

/** The confirm group of the Web UI's move (brief 57 WA.2): the question that
 * names the url, the warnings that apply, then Move and Cancel in the row of
 * the app's `.confirm-group` component (57 WA.12 review D1). It is mounted
 * while the question is open, so the focus moves to Cancel once on arrival,
 * the verb one Tab away. */
function WebConfirm({
  id,
  question,
  local,
  network,
  unsaved,
  busy,
  onMove,
  onCancel,
}: {
  /** The section's id: the group's ids derive from it. */
  id: string
  question: string
  /** The three warnings (WA.4), each shown only when it applies; `local`
   * carries its sentence and the command's address (64 LO.9). */
  local: LocalWarning | null
  network: string | null
  unsaved: string | null
  /** The write runs: both buttons go inactive and Escape is inert (WA.5). */
  busy: boolean
  onMove: () => void
  onCancel: () => void
}) {
  // The focus moves to Cancel, the verb is one Tab away (57 WA.2).
  useEffect(() => {
    document.getElementById(`${id}-cancel`)?.focus()
  }, [id])
  const shown = [
    local !== null ? `${id}-confirm-local` : null,
    network !== null ? `${id}-confirm-network` : null,
    unsaved !== null ? `${id}-confirm-unsaved` : null,
  ].filter((one) => one !== null)
  return (
    <div
      id={`${id}-confirm`}
      className="confirm-group"
      role="group"
      aria-labelledby={`${id}-confirm-question`}
      aria-describedby={shown.length === 0 ? undefined : shown.join(' ')}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onCancel()
      }}
    >
      <p id={`${id}-confirm-question`}>{question}</p>
      {local !== null && (
        <p id={`${id}-confirm-local`} className="notice">
          <Icon name="triangle-alert" />
          <span>{local.text}</span>{' '}
          <code className="mono">
            <CommandText
              template={t('settings-web-moved-command')}
              arg={local.address}
            />
          </code>
        </p>
      )}
      {network !== null && (
        <p id={`${id}-confirm-network`} className="notice">
          <Icon name="triangle-alert" />
          <span>{network}</span>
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
          id={`${id}-cancel`}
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

/** One setting's section that saves (55 NS4c): the intro, the default box
 * field with the notes, the Save button and the section's status inside the
 * fieldset. The value the file has is the base: the read's until a save
 * writes, then the value sent; a ticked box sends the empty string, the
 * manager removing the line. The failures of the write (55 NS4c.7 to NS4c.9):
 * a 422 refusal under the field, the other ones in the section's alert with a
 * Sign in after a 401, and a 409 rebasing the section on the fresh line. The
 * Web UI's section asks first (brief 57): its button opens the confirm group
 * instead of writing, and Move on the group sends (WA.2, WA.5). */
export function SaveSection({
  id,
  setting,
  title,
  intro,
  label,
  save,
  name,
  gateway,
  web,
  note,
  saved,
  refusals,
  busy409,
  onSignedOut,
  onRenewed,
  onDirtyChange,
}: {
  /** The field's id, as the controls' ids derive from it. */
  id: string
  /** The read's row: its value, the default the box shows and its notes. */
  setting: Setting
  title: string
  intro: string
  label: string
  /** The Save button's text. */
  save: string
  /** The setting's name, the PUT's last part and the read's row key. */
  name: string
  /** The gateway's section: the status says the restart or the stop (55 NS4c.6). */
  gateway: boolean
  /** The Web UI's section (brief 57): the button asks first, the group's
   * warning names the other sections' dirtiness, and the 200 hands the page
   * to the app (NS5d). */
  web?: WebSave
  /** A paragraph inside the field, after the field's notes and before the Save
   * button, always visible (65 NS6c.2): what a save leaves behind. Its id is
   * `<id>-note`, named by the box and the input last in their description. */
  note?: string
  /** The saved sentence of a section that restarts nothing (65 NS6c.4): the
   * fresh row's effective. Absent: the range's saved sentence. */
  saved?: (effective: string) => ReactNode
  /** The section's own 422 refusal texts (65 NS6c.5), a key it has no text
   * for shown with api-other. Absent: the shared table of the address and
   * port sections. */
  refusals?: (key: string, args: string[]) => ReactNode
  /** The 409 that is not the clash (65 decision 5): the section's alert with
   * its text, the value kept and no read. Every other 409 key is the clash
   * (55 NS4c.9). */
  busy409?: { key: string; text: string }
  /** Raised when the write answers 403, the manager refusing its user
   * (55 NS4c.8). */
  onSignedOut: (reason: SignedOut) => void
  /** The alert's Sign in dialog: the app's answer, false for another user
   * (55 NS4c.8). */
  onRenewed: (session: Session) => boolean
  /** The section's unsaved changes, said to the page (55 NS4c.3). */
  onDirtyChange: (dirty: boolean) => void
}) {
  // The file's line the section compares with: the read's until a save
  // writes, then the value sent (null for the default). A save sends the row's
  // revision as its `expected` when the row carries one (a converted Bind row,
  // brief 66 BL5s), this line else (LO5).
  const [base, setBase] = useState(setting.value)
  // The row the notes and the default come from: the read's until a save
  // reads again (55 NS4c.6).
  const [row, setRow] = useState(setting)
  const [ticked, setTicked] = useState(setting.value === null)
  // The text the input holds while unticked; ticked, the input shows the
  // default and unticking brings this back (55 NS4c.2).
  const [held, setHeld] = useState(setting.value ?? setting.default ?? '')
  // The page's one check (55 NS4c.4) and the 422 refusal (NS4c.7): the text
  // under the field, the input marked, or the box while the box is ticked.
  const [error, setError] = useState<ReactNode | null>(null)
  // The section's alert after a failure with no field (NS4c.8) or a 409
  // (NS4c.9).
  const [alert, setAlert] = useState<SectionAlert | null>(null)
  // The fresh line of a 409 (NS4c.9), shown while the section is dirty.
  const [clash, setClash] = useState<{ value: string | null } | null>(null)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState<ReactNode>('')
  // The Web UI's confirm group is open (brief 57 WA.2): the question asks
  // before the write, and an edit of the field closes it while no write runs.
  const [askOpen, setAskOpen] = useState(false)
  const ask = useSignInDialog(`${id}-sign-in`)
  const dirty =
    ticked !== (base === null) ||
    (!ticked && held.trim() !== (base ?? '').trim())
  useEffect(() => {
    onDirtyChange(dirty)
  }, [dirty, onDirtyChange])

  /** An edit of the box or the input: the field error goes (NS4c.4, NS4c.7),
   * and an edit that makes the section clean silently drops an alert that has
   * no button (NS4c.8, NS4c.9) and the clash line (NS4c.9), without moving
   * the focus. The open question closes with it, silently (57 WA.2); a write
   * in flight keeps it (WA.5). Text in the input is the user's value and not
   * the default, so typing unticks the box (65 NS6c.3): the Network sections'
   * input is disabled while the box is ticked, so no text reaches an untick
   * there and they behave as today. */
  const edit = (next: { ticked?: boolean; text?: string }) => {
    const nextTicked = next.ticked ?? false
    const nextHeld = next.text ?? held
    setError(null)
    const clean =
      nextTicked === (base === null) &&
      (nextTicked || nextHeld.trim() === (base ?? '').trim())
    if (clean) {
      setAlert((a) => (a !== null && !a.signIn ? null : a))
      setClash(null)
    }
    if (web !== undefined && askOpen && !busy) setAskOpen(false)
    setTicked(nextTicked)
    if (next.text !== undefined) setHeld(next.text)
  }

  /** "Use this value" on the clash line (55 NS4c.9): the box and the input
   * take the fresh value, the line and the alert go, the focus on the box. */
  const takeClash = () => {
    const value = clash?.value ?? null
    flushSync(() => {
      setTicked(value === null)
      setHeld(value ?? '')
      setClash(null)
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
    document.getElementById(`${id}-box`)?.focus()
  }

  /** One failure of the write (55 NS4c.7 to NS4c.9): the 422 refusal under
   * the field, the 409 rebase on the fresh line, or the section's alert. */
  const fail = async (reply: Reply, value: string) => {
    if (reply.status === 401) {
      setAlert({ text: t('session-ended-retry'), signIn: true, error: true })
      setBusy(false)
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (reply.status === 409) {
      // The busy 409 is not the clash (65 decision 5): the page picks by key,
      // so a 409 whose key is the section's busy key is a failure that names
      // no field: the section's alert with its text, the value kept, no read
      // and no clash line. Every other 409 key is the clash (55 NS4c.9).
      if (busy409 !== undefined && apiError(reply.body)?.key === busy409.key) {
        setAlert({ text: busy409.text, signIn: false, error: true })
        setBusy(false)
        return
      }
      setStatus(t('save-rebasing'))
      let fresh: { row: Setting; state: string | null } | null = null
      try {
        const read = await call('/api/settings')
        if (read.ok) fresh = readBack(read.body, name, gateway)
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
      setRow(fresh.row)
      const freshValue = fresh.row.value
      setBase(freshValue)
      if (value === (freshValue ?? '')) {
        setStatus(t('settings-rebased-clean'))
      } else {
        flushSync(() => {
          setClash({ value: freshValue })
          setAlert({ text: t('settings-rebased'), signIn: false, error: false })
          setStatus('')
        })
        // The words are in the DOM before the focus lands on the box, the
        // field's first enabled control.
        document.getElementById(`${id}-box`)?.focus()
      }
      setBusy(false)
      return
    }
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    if (reply.status === 422) {
      // The section's own refusal texts when it has them (65 NS6c.5), else the
      // shared table of the address and port sections.
      const text =
        refusals !== undefined
          ? refusals(key, refusal?.args ?? [])
          : refusalText(key, refusal?.args ?? [], gateway, web !== undefined)
      // The words are in the DOM, and mark the control, before the focus
      // lands: on the input, or on the box while the box is ticked.
      flushSync(() => setError(text))
      document.getElementById(ticked ? `${id}-box` : `${id}-control`)?.focus()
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
        // The write may have landed: the section reads again (NS4c.8).
        text = t('write-timeout')
        reread = true
        break
      case 'client-service-failed':
        if (gateway) {
          // The file was written; the gateway's restart failed (NS4c.8).
          text = t('settings-gateway-restart-failed')
          setBase(value === '' ? null : value)
          reread = true
        } else {
          text = t('request-failed')
        }
        break
      default:
        text = t('request-failed')
    }
    setAlert({ text, signIn: false, error: true })
    if (reread) {
      try {
        const read = await call('/api/settings')
        if (read.ok) {
          const fresh = readBack(read.body, name, gateway)
          if (fresh !== null) setRow(fresh.row)
        }
      } catch {
        // The notes stay as they are.
      }
    }
    setBusy(false)
  }

  /** A sign-in in the alert's dialog: the page stays only for the same user;
   * the alert goes and the focus returns to the section's Save (55 NS4c.8). */
  const signedIn = (session: Session) => {
    if (!onRenewed(session)) return
    setAlert(null)
    ask.close(`${id}-save`)
  }

  const saveNow = async () => {
    if (busy || !dirty) return
    const value = ticked ? '' : held.trim()
    // Ticked, the empty string is the value to send (the manager removes the
    // line); only an unticked empty text is the page's one check (NS4c.4).
    if (!ticked && value === '') {
      // The words are in the DOM, and mark the input, before the focus lands.
      flushSync(() => setError(t('settings-error-empty')))
      document.getElementById(`${id}-control`)?.focus()
      return
    }
    setAlert(null)
    setError(null)
    setBusy(true)
    setStatus(t('save-saving'))
    let reply
    try {
      reply = await call(`/api/settings/${name}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        // The row's revision is the `expected` when the row carries one
        // (brief 66 BL5s), the base line else (LO5).
        body: JSON.stringify({ value, expected: row.revision ?? base ?? '' }),
      })
    } catch {
      // A network failure or the time limit (NS4c.8).
      setBusy(false)
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false, error: true })
      return
    }
    if (!reply.ok) {
      setStatus('')
      await fail(reply, value)
      return
    }
    // The sent value becomes the base: the section turns clean unless the
    // user typed meanwhile (55 NS4c.6).
    setBase(value === '' ? null : value)
    setClash(null)
    let fresh: { row: Setting; state: string | null } | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body, name, gateway)
    } catch {
      fresh = null
    }
    if (fresh === null) {
      setStatus(t('save-saved'))
    } else {
      setRow(fresh.row)
      const effective = fresh.row.effective
      setStatus(
        effective === null
          ? t('save-saved')
          : gateway
            ? fresh.state === 'active' ||
              fresh.state === 'activating' ||
              fresh.state === 'reloading'
              ? t('settings-gateway-saved-restarting', effective)
              : t('settings-gateway-saved-stopped', effective)
            : saved !== undefined
              ? saved(effective)
              : t('settings-range-saved', effective),
      )
    }
    setBusy(false)
  }

  /** "Move web UI…" on a dirty section that passes the empty check (NS4c.4):
   * nothing is sent, the question opens right after the button (57 WA.2). */
  const openAsk = () => {
    if (busy || !dirty || askOpen) return
    const value = ticked ? '' : held.trim()
    if (!ticked && value === '') {
      // The words are in the DOM, and mark the input, before the focus lands.
      flushSync(() => setError(t('settings-error-empty')))
      document.getElementById(`${id}-control`)?.focus()
      return
    }
    setAlert(null)
    setError(null)
    setAskOpen(true)
  }

  /** Cancel or Escape on the open question: it closes and the focus returns to
   * the button (57 WA.2). A write in flight keeps it (WA.5). */
  const closeAsk = () => {
    if (busy) return
    flushSync(() => setAskOpen(false))
    document.getElementById(`${id}-save`)?.focus()
  }

  /** Move on the open question: the one PUT (57 WA.5), then the answer, the
   * group closed before the outcome renders. A 204 reads the page once more
   * and says the web UI already listens there (WA.6); the 200 hands the page
   * to the app once it takes it (WA.7, NS5d part 2), and walks the 204 line
   * until then. */
  const confirmNow = async () => {
    if (busy) return
    const value = ticked ? '' : held.trim()
    setBusy(true)
    setStatus(t('settings-web-moving'))
    let reply
    try {
      reply = await call(`/api/settings/${name}`, {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        // The row's revision is the `expected` when the row carries one
        // (brief 66 BL5s), the base line else (LO5).
        body: JSON.stringify({ value, expected: row.revision ?? base ?? '' }),
      })
    } catch {
      // A network failure or the time limit (NS4c.8).
      flushSync(() => setAskOpen(false))
      setBusy(false)
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false, error: true })
      return
    }
    flushSync(() => setAskOpen(false))
    if (!reply.ok) {
      setStatus('')
      await fail(reply, value)
      return
    }
    if (reply.status === 200 && web?.onMoved !== undefined) {
      const body = reply.body
      let answered: string | null = null
      if (isRecord(body) && typeof body.url === 'string') answered = body.url
      web.onMoved(
        answered ??
          movedUrl(
            ticked ? row.default : held.trim(),
            window.location.hostname,
          ),
        // The way back (WA.7): the address the web UI listened on, the row's
        // effective as the page last read it.
        row.effective,
      )
      setBusy(false)
      return
    }
    // The sent value becomes the base: the section turns clean (WA.6).
    setBase(value === '' ? null : value)
    setClash(null)
    let fresh: { row: Setting; state: string | null } | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body, name, gateway)
    } catch {
      fresh = null
    }
    if (fresh !== null) setRow(fresh.row)
    setStatus(
      fresh === null || fresh.row.effective === null
        ? t('save-saved')
        : t('settings-web-unchanged', fresh.row.effective),
    )
    setBusy(false)
    document.getElementById(`${id}-save`)?.focus()
  }

  // The Web UI's question and warnings, read at every render: the group closes
  // on an edit, so only the other sections' dirtiness moves under an open
  // group, and that warning must follow it live (57 WA.4).
  const moveAsk =
    web !== undefined
      ? webAsk(
          ticked ? row.default : held.trim(),
          row.effective,
          window.location.hostname,
          web.othersDirty,
        )
      : null

  return (
    <>
      <h2>{title}</h2>
      <p className="intro">{intro}</p>
      <DefaultBoxField
        id={id}
        label={label}
        error={error ?? undefined}
        errorAlert
        box={t('field-default')}
        ticked={ticked}
        text={ticked ? (row.default ?? '') : held}
        elsewhere={
          clash !== null && dirty
            ? {
                id: `${id}-elsewhere`,
                value: clash.value,
                onUse: takeClash,
              }
            : undefined
        }
        onTick={(ticked) => edit({ ticked })}
        onText={(text) => edit({ text })}
        sectionNoteId={note !== undefined ? `${id}-note` : undefined}
        after={
          <>
            <Notes setting={row} dirty={dirty} />
            {note !== undefined && (
              <p className="intro" id={`${id}-note`}>
                {note}
              </p>
            )}
            <button
              id={`${id}-save`}
              type="button"
              className="secondary section-save"
              aria-disabled={busy || !dirty ? 'true' : undefined}
              onClick={() => {
                if (web !== undefined) openAsk()
                else void saveNow()
              }}
            >
              {save}
            </button>
            {askOpen && moveAsk !== null && (
              <WebConfirm
                id={id}
                question={moveAsk.question}
                local={moveAsk.local}
                network={moveAsk.network}
                unsaved={moveAsk.unsaved}
                busy={busy}
                onMove={() => void confirmNow()}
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
      />
      {ask.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => ask.close()} />
      )}
    </>
  )
}
