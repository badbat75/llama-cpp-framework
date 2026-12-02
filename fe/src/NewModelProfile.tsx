// The New model profile form (brief 22, slices 22C1 and 22C2, as the "22P/22C
// check (2026-11-26)" amends it): the Models list's `+` and the form it opens,
// the Name field, the Start from picker with its three choices (a model file on
// this node, a Hugging Face repo, a copy of another model profile), Create and
// Cancel, the checks, the create and its answers. It is the list page's own
// (ModelProfiles.tsx), split out of it as RestartOffer.tsx and
// InstanceServerSwitch.tsx were. Every text is in strings/en_US.json.
import { useEffect, useId, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { Icon } from './Icon.tsx'
import {
  CreateField,
  ModelSourceFields,
  useModelSource,
} from './ModelSource.tsx'
import type { ModelProfile } from './ModelProfiles.tsx'
import { useNames } from './names.ts'
import { refusalOf, type RefusalTable } from './refusal.ts'
import { modelProfileHref } from './route.ts'
import type { Session } from './session.ts'
import { copyOptions } from './StartFrom.tsx'
import SignIn from './SignIn.tsx'
import { t } from './strings.ts'

/* ── The New model profile form (brief 22, slice 22C1) ─────────────────── */

/** The name a model profile accepts (22 C.4), the rule the manager answers with
 * in `invalid-model-profile-id`. */
const NAME_ALLOWED = /^[A-Za-z0-9._-]+$/

/** The create answers with the words of its own keys; each key is one literal
 * t() call, as every page's table is. The field a refusal marks is the one the
 * reply names, except the taken name: the manager's 409 names no field and it
 * is Name's (22 C.6). */
const CREATE_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'invalid-model-profile-id':
        return t('api-invalid-model-profile-id', ...args)
      case 'model-profile-name-taken':
        return t('api-model-profile-name-taken', ...args)
      case 'no-model-profile-named':
        return t('api-no-model-profile-named', ...args)
      case 'comment-markers':
        return t('api-comment-markers', ...args)
      case 'model-profile-no-model':
        return t('api-model-profile-no-model', ...args)
      // 28 V2b.6: the name is changed with the pencil, never as a setting.
      case 'model-profile-name-key':
        return t('api-model-profile-name-key', ...args)
      default:
        return undefined
    }
  },
  field: (key) => (key === 'model-profile-name-taken' ? 'id' : undefined),
}

/**
 * The list's add (22 C.1a): a `+` right after the note that belongs to the
 * table, disclosing the New model profile form after it. Everything the visitor
 * typed is the form's own, so closing it clears all of it (22 C.3).
 */
export function NewProfile({
  rows,
  onRenewed,
  onRefresh,
}: {
  rows: ModelProfile[]
  onRenewed: (session: Session) => boolean
  onRefresh: () => void
}) {
  const opener = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  // A create is in flight: the form stays open with it (17b review R1).
  const sendingRef = useRef(false)

  /** Cancel, Escape, or the `+` pressed again: the form goes with every field,
   * error and alert, `aria-expanded` is false, and the focus returns to the `+`
   * (22 C.3). Nothing closes while a create runs. */
  function close() {
    if (sendingRef.current) return
    setOpen(false)
    opener.current?.focus()
  }

  return (
    <>
      <button
        ref={opener}
        type="button"
        id="model-profiles-new"
        className="ot-add"
        aria-expanded={open}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <Icon name="plus" />
        <span className="visually-hidden">{t('model-profiles-new')}</span>
      </button>
      {open && (
        <NewProfileForm
          rows={rows}
          sendingRef={sendingRef}
          onClose={close}
          onRenewed={onRenewed}
          onRefresh={onRefresh}
        />
      )}
    </>
  )
}

/**
 * The form itself, mounted while it is open (22 C.1): the note, the Name, the
 * Start from picker with its three choices (a model file on this node, a
 * Hugging Face repo, a copy of another profile), Create and Cancel, the folder's
 * and the listing's state lines, the form's own status line and alert place.
 */
function NewProfileForm({
  rows,
  sendingRef,
  onClose,
  onRenewed,
  onRefresh,
}: {
  rows: ModelProfile[]
  /** Set while the POST runs, read by the close (17b review R1). */
  sendingRef: { current: boolean }
  onClose: () => void
  onRenewed: (session: Session) => boolean
  /** The list read again with the form left open (22 C.7). */
  onRefresh: () => void
}) {
  const names = useNames()
  const uid = useId()
  const titleId = `${uid}-title`
  const nameId = `${uid}-name`
  const fileRadioId = `${uid}-file-radio`
  const hfRadioId = `${uid}-hf-radio`
  const copyRadioId = `${uid}-copy-radio`
  const fileId = `${uid}-file`
  const listId = `${uid}-list`
  const hfId = `${uid}-hf`
  const showId = `${uid}-show`
  const quantId = `${uid}-quant`
  const copyId = `${uid}-copy`
  const [name, setName] = useState('')
  const [source, setSource] = useState<'file' | 'hf' | 'copy'>('file')
  const [from, setFrom] = useState('')
  const [errors, setErrors] = useState<{
    id?: string
    model?: string
    hf?: string
    from?: string
  }>({})
  const [sent, setSent] = useState(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const [asking, setAsking] = useState(false)
  // Where a sign-in in the dialog sends the focus back to (22 C.7).
  const signedInTo = useRef<'create' | 'folder' | 'quants'>('create')
  // The file and Hugging Face fields are the shared picker's (22 E.0): it asks
  // this form for the texts under them, its status line and alert, and the
  // sign-in.
  const ctl = useModelSource(
    { file: fileId, list: listId, hf: hfId, show: showId, quant: quantId },
    {
      setError: (key, text) =>
        setErrors((prev) =>
          text === undefined && prev[key] === undefined
            ? prev
            : { ...prev, [key]: text },
        ),
      setStatus,
      setAlert,
      onSession: (to) => {
        signedInTo.current = to
      },
      openSignIn: () => setAsking(true),
    },
    true,
  )
  const { picked, text, hfPick } = ctl

  // The Name takes the focus when the form opens (22 C.1).
  useEffect(() => {
    document.getElementById(nameId)?.focus()
  }, [nameId])

  /** Create: the page's checks in their order, the focus on the first field
   * that fails, nothing sent while any fails (22 C.4). */
  function create() {
    if (sendingRef.current) return
    const id = name.trim()
    const next: {
      id?: string
      model?: string
      hf?: string
      from?: string
    } = {}
    if (id === '') next.id = t('field-error-required')
    else if (!NAME_ALLOWED.test(id))
      next.id = t('api-invalid-model-profile-id', id)
    else if (rows.some((r) => r.id.toLowerCase() === id.toLowerCase()))
      next.id = t('api-model-profile-name-taken', id)
    // A file choice with no pick sends nothing, whatever the box holds. The
    // words go under the box only when it has text in them to point at (22 C.4).
    let needsPick = false
    if (source === 'file') {
      if (picked === '') {
        needsPick = true
        if (text.trim() !== '') next.model = t('field-error-pick-file')
      } else if (/[;#]/.test(picked))
        next.model = t('field-error-comment-markers')
    } else if (source === 'hf') {
      // Typed text is never a value: only a picked quant is (22 P.2, C.4).
      if (hfPick === null) next.hf = t('field-error-pick-quant')
    } else if (from === '') {
      next.from = t('field-error-choose')
    }
    const field =
      next.id !== undefined
        ? nameId
        : next.model !== undefined
          ? fileId
          : next.hf !== undefined
            ? hfId
            : next.from !== undefined
              ? copyId
              : null
    if (field !== null) {
      // The error is in the DOM, and names the field, before the focus lands
      // (17b review D1).
      flushSync(() => setErrors(next))
      document.getElementById(field)?.focus()
      return
    }
    if (needsPick) {
      // An empty box is the one field that has to be filled: the focus goes
      // there, its state line already says what the folder holds (22 C.4).
      document.getElementById(fileId)?.focus()
      return
    }
    setErrors({})
    void send(id)
  }

  async function send(id: string) {
    sendingRef.current = true
    setSent(true)
    setAlert(null)
    setStatus(t('create-creating'))
    const body =
      source === 'copy'
        ? { id, from }
        : source === 'hf'
          ? // The create checked the pick (22 C.4), so it is there.
            { id, values: hfPick! }
          : { id, values: { model: picked } }
    let answer: Reply | undefined
    try {
      answer = await call('/api/profiles/model', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      })
    } catch {
      answer = undefined
    }
    sendingRef.current = false
    setSent(false)
    setStatus('')
    const reply = answer
    if (reply === undefined) {
      setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    if (reply.status === 201) {
      // The new profile's page, whose h1 takes the focus (22 C.5a).
      window.location.hash = modelProfileHref(id)
      return
    }
    if (sessionEnded(reply)) {
      // A sign-in from here returns the focus to Create (22 C.7), whatever an
      // earlier read of this form asked for.
      signedInTo.current = 'create'
      setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    const key = apiError(reply.body)?.key
    if (key === 'client-timeout') {
      // It may or may not have been created: the list read again says (22 C.7).
      setAlert({ text: t('create-unknown'), signIn: false })
      onRefresh()
      return
    }
    if (key === 'client-unavailable') {
      setAlert({ text: t('api-client-unavailable'), signIn: false })
      return
    }
    const refusal = refusalOf(reply.body, CREATE_REFUSALS)
    // The name is changed with the pencil, so its refusal marks no field (28 V2b.6).
    const field = key === 'model-profile-name-key' ? undefined : refusal?.field
    // The field the reply names, as this form's own key: the two Hugging Face
    // spellings are the one repo field (22 C.6).
    const at =
      field === 'id'
        ? 'id'
        : field === 'from'
          ? 'from'
          : field === 'model'
            ? 'model'
            : field === 'hf-repo' || field === 'hf-file'
              ? 'hf'
              : null
    const box =
      at === 'id'
        ? nameId
        : at === 'from'
          ? copyId
          : at === 'model'
            ? fileId
            : at === 'hf'
              ? hfId
              : null
    if (refusal !== undefined && at !== null && box !== null) {
      flushSync(() => setErrors({ [at]: refusal.text }))
      document.getElementById(box)?.focus()
      return
    }
    setAlert({
      text:
        refusal?.text ??
        (reply.status === 422 && key !== undefined
          ? t('api-other', key)
          : t('request-failed')),
      signIn: false,
    })
  }

  /** A sign-in in the dialog (22 C.7): the form keeps what was typed and
   * picked, nothing is sent again, and the focus returns to what asked (Create,
   * Show quants, the folder's line). */
  function signedIn(session: Session) {
    const kept = onRenewed(session)
    const to = signedInTo.current
    flushSync(() => {
      setAsking(false)
      if (!kept) return
      if (to === 'folder') ctl.setFolder({ state: 'loading' })
      else setAlert(null)
    })
    if (!kept) return
    if (to === 'create') document.getElementById('create-button')?.focus()
    else if (to === 'quants') document.getElementById(showId)?.focus()
    else void ctl.readFolder()
  }

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById('session-sign-in')?.focus()
  }

  return (
    <>
      <form
        aria-labelledby={titleId}
        onSubmit={(e) => {
          e.preventDefault()
          create()
        }}
        onKeyDown={(e) => {
          // Escape closes the form, as Cancel does; not while a create runs.
          if (e.key === 'Escape' && !sendingRef.current) onClose()
        }}
      >
        <h2 id={titleId}>{t('model-profiles-new-title')}</h2>
        <p className="note">{t('model-profiles-new-note')}</p>
        <CreateField
          id={nameId}
          label={t('model-profile-name')}
          hint={t('model-profile-name-hint')}
          error={errors.id}
        >
          <input
            id={nameId}
            type="text"
            className="mono"
            spellCheck={false}
            autoCapitalize="off"
            autoCorrect="off"
            autoComplete="off"
            value={name}
            onChange={(e) => {
              setName(e.target.value)
              setErrors((prev) =>
                prev.id === undefined ? prev : { ...prev, id: undefined },
              )
            }}
            {...(errors.id === undefined
              ? {}
              : {
                  'aria-invalid': true,
                  'aria-describedby': `${nameId}-error`,
                })}
          />
        </CreateField>
        <fieldset className="field">
          <legend className="field-label">
            {t('model-profile-start-from')}
          </legend>
          <div className="field-control">
            <label htmlFor={fileRadioId}>
              <input
                id={fileRadioId}
                type="radio"
                name={`${uid}-source`}
                checked={source === 'file'}
                onChange={() => setSource('file')}
              />
              {t('model-source-file')}
            </label>
            <label htmlFor={hfRadioId}>
              <input
                id={hfRadioId}
                type="radio"
                name={`${uid}-source`}
                checked={source === 'hf'}
                onChange={() => setSource('hf')}
              />
              {t('model-source-hf')}
            </label>
            {rows.length > 0 && (
              <label htmlFor={copyRadioId}>
                <input
                  id={copyRadioId}
                  type="radio"
                  name={`${uid}-source`}
                  checked={source === 'copy'}
                  onChange={() => setSource('copy')}
                />
                {t('model-source-copy')}
              </label>
            )}
          </div>
        </fieldset>
        <ModelSourceFields
          ctl={ctl}
          source={source === 'copy' ? null : source}
          errors={errors}
          onSignIn={() => {
            signedInTo.current = 'folder'
            setAsking(true)
          }}
        />
        {rows.length > 0 && (
          <CreateField
            id={copyId}
            label={t('model-profile-copy-from')}
            hint={t('model-profile-copy-hint')}
            error={errors.from}
            hidden={source !== 'copy'}
          >
            <select
              id={copyId}
              value={from}
              onChange={(e) => {
                setFrom(e.target.value)
                setErrors((prev) =>
                  prev.from === undefined ? prev : { ...prev, from: undefined },
                )
              }}
              {...(errors.from === undefined
                ? {}
                : {
                    'aria-invalid': true,
                    'aria-describedby': `${copyId}-error`,
                  })}
            >
              <option value="">{t('model-profile-copy-choose')}</option>
              {copyOptions(
                rows.map((r) => ({
                  id: r.id,
                  name: r.name ?? names.nameOf('model', r.id),
                })),
              ).map((o) => (
                <option key={o.id} value={o.id}>
                  {o.name}
                </option>
              ))}
            </select>
          </CreateField>
        )}
        <p role="status" className="save-status" aria-live="polite">
          {status}
        </p>
        {alert !== null && (
          <p role="alert" className="save-alert">
            {alert.text}
          </p>
        )}
        {alert?.signIn && (
          <button
            type="button"
            id="session-sign-in"
            className="secondary"
            onClick={() => {
              // Where the focus returns after a sign-in is what asked: Create
              // for a create, Show quants for a listing (22 C.7, P.10). The
              // read that raised the alert says which.
              setAsking(true)
            }}
          >
            {t('session-sign-in')}
          </button>
        )}
        <div className="save-actions">
          <button
            type="submit"
            id="create-button"
            className="primary"
            aria-disabled={sent || undefined}
          >
            {t('create-button')}
          </button>
          <button
            type="button"
            className="secondary"
            aria-disabled={sent || undefined}
            onClick={onClose}
          >
            {t('create-cancel')}
          </button>
        </div>
      </form>
      {asking && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={signedIn}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </>
  )
}
