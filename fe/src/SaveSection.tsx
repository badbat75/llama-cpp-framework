// The section a settings page saves (fe/briefs/55-network-saves.md, slice
// NS4c): one setting's default box field with the Save button, the section's
// status and its alert, used by the Network page's Instances port range and the
// System page's models folder (fe/briefs/65-models-dir-save.md, slice NS6c).
// What the models folder's save needs the range's does not is optional, so the
// range renders and behaves as today: a note after the field's notes (65
// decision 2), the saved sentence (65 NS6c.4), the refusal texts of one key set
// (NS6c.5) and the busy 409 that is not the clash (65 decision 5). So is what
// the System page's session timeout needs (brief 133): the hint, a numeric input
// with its unit, the box's text, the page's own check and a warning. The web UI's
// section was a default box field until brief 66 (slice 66b) gave it the Bind
// choice; it is WebBindSection's own now.
import { useEffect, useState, type ReactNode } from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked, type Reply } from './api.ts'
import { DefaultBoxField } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { Notes, settingIn, type Setting } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** One section's row in a read after its save: null when the body is not one.
 * The write's own body is not read; the slice building the route may answer what
 * it likes. */
function readBack(body: unknown, setting: string): Setting | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  return settingIn(body.settings[setting])
}

/** The section's alert after a failure with no field (55 NS4c.8) or after a
 * 409 (NS4c.9): `signIn` adds the Sign in button, `error` the error colour
 * (the rebased words are no error). */
type SectionAlert = { text: ReactNode; signIn: boolean; error: boolean }

/** The text of a 422 refusal under the section's field (55 NS4c.7), whatever
 * `field` the reply names; a key the page has no text for shows api-other with
 * the key. The Instances' own settings-range-invalid; the port refusals are the
 * api texts on every page (57 decision 5). */
function refusalText(key: string, args: string[]): string {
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
      return t('settings-range-invalid', ...args)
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

/** One setting's section that saves (55 NS4c): the intro, the default box
 * field with the notes, the Save button and the section's status inside the
 * fieldset. The value the file has is the base: the read's until a save
 * writes, then the value sent; a ticked box sends the empty string, the
 * manager removing the line. The failures of the write (55 NS4c.7 to NS4c.9):
 * a 422 refusal under the field, the other ones in the section's alert with a
 * Sign in after a 401, and a 409 rebasing the section on the fresh line. */
export function SaveSection({
  id,
  setting,
  title,
  intro,
  label,
  hint,
  unit,
  box,
  check,
  warning,
  save,
  name,
  note,
  saved,
  refusals,
  afterError,
  busy409,
  below,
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
  /** The field's About hint. */
  hint?: string
  /** The unit of a number: the input takes the numeric keyboard with it. */
  unit?: string
  /** The default box's text. Absent: `default`. */
  box?: string
  /** The page's check of a typed value, after the empty one: the error text,
   * or null when the value is sent (brief 133.3). */
  check?: (value: string) => string | null
  /** A warning about the value the input shows, null for none: a Notice under
   * the field that blocks nothing (brief 133.8). */
  warning?: (text: string) => string | null
  /** The Save button's text. */
  save: string
  /** The setting's name, the PUT's last part and the read's row key. */
  name: string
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
  /** What stands right after the error for a given 422 refusal, dropped with
   * it (125 MW125.6). */
  afterError?: (key: string, args: string[]) => ReactNode
  /** The 409 that is not the clash (65 decision 5): the section's alert with
   * its text, the value kept and no read. Every other 409 key is the clash
   * (55 NS4c.9). */
  busy409?: { key: string; text: ReactNode }
  /** What stands after the fieldset, given the effective value of the row
   * last read. */
  below?: (effective: string | null) => ReactNode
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
  // What the refusal shows after its error (125 MW125.6).
  const [extra, setExtra] = useState<ReactNode>(null)
  // The section's alert after a failure with no field (NS4c.8) or a 409
  // (NS4c.9).
  const [alert, setAlert] = useState<SectionAlert | null>(null)
  // The fresh line of a 409 (NS4c.9), shown while the section is dirty.
  const [clash, setClash] = useState<{ value: string | null } | null>(null)
  const [busy, setBusy] = useState(false)
  const [status, setStatus] = useState<ReactNode>('')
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
   * the focus. Text in the input is the user's value and not the default, so
   * typing unticks the box (65 NS6c.3): the Network sections' input is disabled
   * while the box is ticked, so no text reaches an untick there and they
   * behave as today. */
  const edit = (next: { ticked?: boolean; text?: string }) => {
    const nextTicked = next.ticked ?? false
    const nextHeld = next.text ?? held
    setError(null)
    setExtra(null)
    const clean =
      nextTicked === (base === null) &&
      (nextTicked || nextHeld.trim() === (base ?? '').trim())
    if (clean) {
      setAlert((a) => (a !== null && !a.signIn ? null : a))
      setClash(null)
    }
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
      let fresh: Setting | null = null
      try {
        const read = await call('/api/settings')
        if (read.ok) fresh = readBack(read.body, name)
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
      setRow(fresh)
      const freshValue = fresh.value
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
          : refusalText(key, refusal?.args ?? [])
      // The words are in the DOM, and mark the control, before the focus
      // lands: on the input, or on the box while the box is ticked.
      flushSync(() => {
        setError(text)
        setExtra(afterError?.(key, refusal?.args ?? []))
      })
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
      default:
        text = t('request-failed')
    }
    setAlert({ text, signIn: false, error: true })
    if (reread) {
      try {
        const read = await call('/api/settings')
        if (read.ok) {
          const fresh = readBack(read.body, name)
          if (fresh !== null) setRow(fresh)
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

  const text = ticked ? (row.default ?? '') : held
  const warned = warning?.(text) ?? null

  const saveNow = async () => {
    if (busy || !dirty) return
    const value = ticked ? '' : held.trim()
    // Ticked, the empty string is the value to send (the manager removes the
    // line); only an unticked empty text is the page's one check (NS4c.4).
    const invalid = ticked
      ? null
      : value === ''
        ? t('settings-error-empty')
        : (check?.(value) ?? null)
    if (invalid !== null) {
      // The words are in the DOM, and mark the input, before the focus lands.
      flushSync(() => setError(invalid))
      document.getElementById(`${id}-control`)?.focus()
      return
    }
    setAlert(null)
    setError(null)
    setExtra(null)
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
    let fresh: Setting | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body, name)
    } catch {
      fresh = null
    }
    if (fresh === null) {
      setStatus(t('save-saved'))
    } else {
      setRow(fresh)
      const effective = fresh.effective
      setStatus(
        effective === null
          ? t('save-saved')
          : saved !== undefined
            ? saved(effective)
            : t('settings-range-saved', effective),
      )
    }
    setBusy(false)
  }

  return (
    <>
      <h2>{title}</h2>
      <p className="intro">{intro}</p>
      <DefaultBoxField
        id={id}
        label={label}
        hint={hint}
        unit={unit}
        numeric={unit !== undefined}
        error={error ?? undefined}
        errorAlert
        box={box ?? t('field-default')}
        ticked={ticked}
        text={text}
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
        sectionNoteId={
          note !== undefined
            ? `${id}-note`
            : warned !== null
              ? `${id}-warning`
              : undefined
        }
        after={
          <>
            {extra}
            <Notes setting={row} dirty={dirty} />
            {warned !== null && (
              <p className="notice" id={`${id}-warning`}>
                <Icon name="triangle-alert" />
                <span>{warned}</span>
              </p>
            )}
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
              onClick={() => void saveNow()}
            >
              {save}
            </button>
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
      {below?.(row.effective)}
      {ask.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => ask.close()} />
      )}
    </>
  )
}
