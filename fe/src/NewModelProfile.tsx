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
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { offerStart } from './DownloadPanel.tsx'
import { Icon } from './Icon.tsx'
import { EngineRadios, EnginesUnread } from './EngineChoice.tsx'
import { LLAMA, STRATA, engineEntries, useEngines } from './engines.ts'
import { type NameOf } from './Instances.tsx'
import {
  CreateField,
  ModelSourceFields,
  fileBaseName,
  useModelSource,
} from './ModelSource.tsx'
import type { ModelProfile } from './ModelProfiles.tsx'
import { useNames } from './names.ts'
import { isNameRefusal, refusalOf, type RefusalTable } from './refusal.ts'
import { modelProfileHref } from './route.ts'
import type { Session } from './session.ts'
import { copyOptions } from './StartFrom.tsx'
import SignIn from './SignIn.tsx'
import { t } from './strings.ts'
import { reasonWords } from './unfit.ts'
import { revealForm } from './revealForm.ts'

/** The drafter kinds the download job can fetch (brief 48, 48.1): the sidecar
 * holds the kind as the listing spells it; any other kind, Eagle3 included, is
 * left out, the job cannot fetch it. */
const DOWNLOAD_SIDECAR_KINDS = new Set(['MTP', 'DFLASH', 'DSPARK'])

/* ── The New model profile form (brief 22, slice 22C1) ─────────────────── */

/** The create answers with the words of its own keys; each key is one literal
 * t() call, as every page's table is, but the download warning's (brief 44,
 * DW6b), whose `reasonWords` fills with the instance by name. The field a
 * refusal marks is the one the reply names, except the taken name: the
 * manager's 409 names no field and it is Name's (22 C.6). */
function createRefusals(nameOf: NameOf): RefusalTable {
  return {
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
        // Brief 44 (DW6b): a create that asks for a download the instance cannot
        // write: the model profile, the instance by name, the folder, the account.
        case 'models-dir-not-writable':
          return reasonWords({ key, args }, nameOf)
        default:
          return undefined
      }
    },
    field: (key) => (key === 'model-profile-name-taken' ? 'id' : undefined),
  }
}

/** The source of a new profile: a model file, a Hugging Face repo or a copy
 * (llama.cpp), or an empty profile or a copy (Strata, brief 98.5). */
type Source = 'file' | 'hf' | 'copy' | 'empty'

/**
 * The list's add (22 C.1a): a `+` right after the note that belongs to the
 * table, disclosing the New model profile form after it. Everything the visitor
 * typed is the form's own, so closing it clears all of it (22 C.3).
 */
export function NewProfile({
  rows,
  nameOf,
  onRenewed,
  onRefresh,
  onDownloadStarted,
  onDownloadUnsure,
}: {
  rows: ModelProfile[]
  /** The name of an instance by its id, for the download warning's words
   * (brief 44, DW6b). */
  nameOf: NameOf
  onRenewed: (session: Session) => boolean
  onRefresh: () => void
  /** A download started (brief 48, 48.4): the Download panel shows it and takes
   * the focus. */
  onDownloadStarted: () => void
  /** A download start the manager did not answer in time (brief 48, 48.8): the
   * Download panel reads the jobs at once. */
  onDownloadUnsure: () => void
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

  /** A 202 (brief 48, 48.4): the form goes as Cancel closes it, but the focus
   * goes to the Download panel's heading, not the `+`. */
  function started() {
    sendingRef.current = false
    setOpen(false)
    onDownloadStarted()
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
          nameOf={nameOf}
          sendingRef={sendingRef}
          onClose={close}
          onRenewed={onRenewed}
          onRefresh={onRefresh}
          onStarted={started}
          onUnsure={onDownloadUnsure}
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
  nameOf,
  sendingRef,
  onClose,
  onRenewed,
  onRefresh,
  onStarted,
  onUnsure,
}: {
  rows: ModelProfile[]
  /** The name of an instance by its id, for the download warning's words
   * (brief 44, DW6b). */
  nameOf: NameOf
  /** Set while the POST runs, read by the close (17b review R1). */
  sendingRef: { current: boolean }
  onClose: () => void
  onRenewed: (session: Session) => boolean
  /** The list read again with the form left open (22 C.7). */
  onRefresh: () => void
  /** A download started (brief 48, 48.4): closes the form, the panel takes the
   * focus. */
  onStarted: () => void
  /** A download start not confirmed (brief 48, 48.8): the panel reads the jobs. */
  onUnsure: () => void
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
  const [source, setSource] = useState<Source>('file')
  const [from, setFrom] = useState('')
  // The engine the profile is made for (98.3); llama.cpp until another is chosen.
  const [engine, setEngine] = useState(LLAMA)
  const engines = useEngines()
  const strata = engine === STRATA
  // A Strata profile starts empty or as a copy (98.5); its first choice says so.
  const first: Source = strata ? 'empty' : 'file'
  // The copy choice lists the profiles of the chosen engine only (98.4).
  const copyRows = rows.filter((r) =>
    (engineEntries(r) ?? []).some((e) => e.id === engine),
  )
  const [errors, setErrors] = useState<{
    id?: string
    model?: string
    hf?: string
    from?: string
  }>({})
  const [sent, setSent] = useState(false)
  // Gone before the names read answered: the page does not move (28 V2e.3).
  const alive = useRef(true)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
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
  /** A switch of the source, with the gated line of the picker dropped (33 E3.3). */
  const chooseSource = (next: Source) => {
    setSource(next)
    ctl.dropGated()
  }
  /** A new engine: the source is its first choice, the copy and its error go,
   * the Name and the focus stay (98.4). */
  const chooseEngine = (next: string) => {
    setEngine(next)
    setFrom('')
    setErrors((prev) =>
      prev.from === undefined ? prev : { ...prev, from: undefined },
    )
    chooseSource(next === STRATA ? 'empty' : 'file')
  }
  const { picked, text, hfPick } = ctl

  // The Name takes the focus when the form opens (22 C.1).
  useEffect(() => {
    document.getElementById(nameId)?.focus()
    revealForm(document.getElementById(titleId)?.closest('form') ?? null)
  }, [nameId, titleId])

  /** Create: the page's checks in their order, the focus on the first field
   * that fails, nothing sent while any fails (22 C.4). The Name is sent as
   * typed; the manager answers its refusals (28 V2e.2). */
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
    } else if (source === 'copy' && from === '') {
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
    // The Hugging Face choice starts a download, not a create (brief 48,
    // CM7a): its own request, and the profile is made when the download ends.
    if (source === 'hf') {
      void startDownload(id)
      return
    }
    void send(id)
  }

  async function send(id: string) {
    sendingRef.current = true
    const hashAtSend = window.location.hash
    setSent(true)
    setAlert(null)
    setStatus(t('create-creating'))
    // create() sent the Hugging Face choice to its download, so only the file
    // and the copy reach here.
    // A Strata profile names its engine (98.5); a llama.cpp one sends none.
    if (strata) void engines.read()
    const body = strata
      ? source === 'copy'
        ? { engine: STRATA, name: id, from }
        : { engine: STRATA, name: id }
      : source === 'copy'
        ? { name: id, from }
        : { name: id, values: { model: picked } }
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
    const reply = answer
    const made =
      reply?.status === 201 && isRecord(reply.body) ? reply.body.id : undefined
    if (typeof made === 'string' && made !== '') {
      // The names are read before the page moves (28 V2e.3): a failed read still
      // goes on, and the form stays in its sending state until then.
      await names.read().catch(() => false)
      // A hash moved while the names were read is a page change the unmount has
      // not reached yet (the hashchange event comes after this read answers).
      if (!alive.current || window.location.hash !== hashAtSend) {
        sendingRef.current = false
        return
      }
      window.location.hash = modelProfileHref(made)
      return
    }
    sendingRef.current = false
    setSent(false)
    setStatus('')
    if (reply === undefined) {
      setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    if (reply.status === 201) {
      // A reply with no id is unknown, as a timeout is (28 V2e.3).
      setAlert({ text: t('create-unknown'), signIn: false })
      onRefresh()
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
    if (key === 'client-timeout' || key === 'client-unavailable') {
      // The manager did not answer, or did not answer in time: it may or may not
      // have been created, so the list read again says (22 C.7, 28 V2e.3).
      setAlert({ text: t('create-unknown'), signIn: false })
      onRefresh()
      return
    }
    const refusal = refusalOf(reply.body, createRefusals(nameOf))
    // The name is changed with the pencil, so its refusal marks no field (28 V2b.6).
    const field = key === 'model-profile-name-key' ? undefined : refusal?.field
    // The field the reply names, as this form's own key: the two Hugging Face
    // spellings are the one repo field (22 C.6).
    const at =
      refusal !== undefined && isNameRefusal(key ?? '', field)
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

  /** The download start (brief 48, CM7a): the Hugging Face pick sends POST
   *  /api/downloads with the repo, the file, the sidecars and the trimmed name,
   *  and no profile create (48.1). A 202 closes the form as Cancel does, but the
   *  focus goes to the Download panel's heading (48.4). Every other answer keeps
   *  the form: the name refusals mark Name (48.5), the rest are the alert's
   *  (48.6 to 48.8). */
  async function startDownload(id: string) {
    sendingRef.current = true
    setSent(true)
    setAlert(null)
    setStatus(t('create-download-starting'))
    // The create checked the pick (22 C.4), so the row and its value are there.
    const row = ctl.quantAt === null ? undefined : ctl.quants?.[ctl.quantAt]
    const hfRepo = hfPick?.['hf-repo'] ?? ''
    // The repo is the pick's value up to its last `:` (48.1).
    const colon = hfRepo.lastIndexOf(':')
    const repo = colon < 0 ? hfRepo : hfRepo.slice(0, colon)
    const sidecars: string[] = []
    if (typeof row?.sidecars?.mmproj === 'string') sidecars.push('mmproj')
    const drafter = row?.sidecars?.drafter
    if (
      drafter !== undefined &&
      drafter !== null &&
      DOWNLOAD_SIDECAR_KINDS.has(drafter.kind.toUpperCase())
    )
      sidecars.push(drafter.kind)
    const body = { repo, file: row?.file ?? '', sidecars, name: id }
    let answer: Reply | undefined
    try {
      answer = await call('/api/downloads', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(body),
      })
    } catch {
      answer = undefined
    }
    const reply = answer
    // Every answer but a 202 keeps the form: the name becomes what was sent,
    // trimmed, and the repo box keeps what was typed or picked, tag included,
    // untouched (48.5, 48.6).
    setName(id)
    sendingRef.current = false
    setSent(false)
    setStatus('')
    if (reply === undefined) {
      // A network failure (48.7).
      setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    // A 202 with a string job: the download started (48.4). The panel shows the
    // start at once (brief 50, 50.1): the job, the trimmed name and the repo,
    // until its first read replaces them.
    const job =
      reply.status === 202 && isRecord(reply.body) ? reply.body.job : undefined
    if (typeof job === 'string' && job !== '') {
      offerStart({ job, name: id, repo })
      onStarted()
      return
    }
    if (sessionEnded(reply)) {
      // A sign-in from here returns the focus to the submit button (48.7).
      signedInTo.current = 'create'
      setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    const error = apiError(reply.body)
    const key = error?.key
    // The name refusals mark Name, as the create does (48.5).
    if (
      (reply.status === 409 && key === 'model-profile-name-taken') ||
      (reply.status === 422 && key === 'invalid-model-profile-id')
    ) {
      const text =
        key === 'model-profile-name-taken'
          ? t('api-model-profile-name-taken', ...(error?.args ?? []))
          : t('api-invalid-model-profile-id', ...(error?.args ?? []))
      flushSync(() => setErrors({ id: text }))
      document.getElementById(nameId)?.focus()
      return
    }
    if (reply.status === 409 && key === 'download-busy') {
      setAlert({ text: t('api-download-busy'), signIn: false })
      return
    }
    if (reply.status === 422 && key === 'not-on-this-os') {
      setAlert({ text: t('api-not-on-this-os'), signIn: false })
      return
    }
    if (reply.status === 503 && key === 'client-unavailable') {
      setAlert({ text: t('api-client-unavailable'), signIn: false })
      return
    }
    if (reply.status === 504 && key === 'client-timeout') {
      // Not confirmed: the Download panel reads the jobs at once (48.8).
      setAlert({ text: t('download-start-unknown'), signIn: false })
      onUnsure()
      return
    }
    if (reply.status === 422 && key !== undefined) {
      setAlert({ text: t('api-other', key), signIn: false })
      return
    }
    // A 400, a 2xx without a string job, any other reply (48.7).
    setAlert({ text: t('request-failed'), signIn: false })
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

  // The picked quant's sidecars, as the request's `sidecars` reads them (brief
  // 48, 48.1): the projector when the row pairs one, the drafter when its kind
  // is one the job can fetch. The lines in the quants group say the same
  // (48.3, brief 50, 50.2).
  const pickedRow =
    source === 'hf' && ctl.quantAt !== null
      ? ctl.quants?.[ctl.quantAt]
      : undefined
  const mmprojFile =
    typeof pickedRow?.sidecars?.mmproj === 'string'
      ? pickedRow.sidecars.mmproj
      : null
  const drafterSidecar =
    pickedRow?.sidecars?.drafter != null &&
    DOWNLOAD_SIDECAR_KINDS.has(pickedRow.sidecars.drafter.kind.toUpperCase())
      ? pickedRow.sidecars.drafter
      : null

  return (
    <>
      <form
        className="form-in-place"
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
        {engines.unread && <EnginesUnread onRead={engines.read} />}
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
        {engines.ids.length >= 2 && (
          <EngineRadios
            id={uid}
            ids={engines.ids}
            engine={engine}
            onEngine={chooseEngine}
            note={strata ? t('model-profile-strata-note') : undefined}
          />
        )}
        {/* One radio asks no question: Strata with nothing to copy has no
            Start from (106.21). */}
        {(!strata || copyRows.length > 0) && (
          <fieldset className="field" aria-labelledby={`${uid}-start-from`}>
            <legend>
              <span className="field-label" id={`${uid}-start-from`}>
                {t('model-profile-start-from')}
              </span>
            </legend>
            <div className="field-control radio-list">
              <label htmlFor={fileRadioId}>
                <input
                  id={fileRadioId}
                  type="radio"
                  name={`${uid}-source`}
                  checked={source === first}
                  onChange={() => chooseSource(first)}
                />
                {strata ? t('model-source-defaults') : t('model-source-file')}
              </label>
              {!strata && (
                <label htmlFor={hfRadioId}>
                  <input
                    id={hfRadioId}
                    type="radio"
                    name={`${uid}-source`}
                    checked={source === 'hf'}
                    onChange={() => chooseSource('hf')}
                  />
                  {t('model-source-hf')}
                </label>
              )}
              {copyRows.length > 0 && (
                <label htmlFor={copyRadioId}>
                  <input
                    id={copyRadioId}
                    type="radio"
                    name={`${uid}-source`}
                    checked={source === 'copy'}
                    onChange={() => chooseSource('copy')}
                  />
                  {t('model-source-copy')}
                </label>
              )}
            </div>
          </fieldset>
        )}
        {!strata && (
          <ModelSourceFields
            ctl={ctl}
            source={source === 'file' || source === 'hf' ? source : null}
            errors={errors}
            hfHint={t('model-profile-hf-download-hint')}
            sidecarLines={
              mmprojFile === null && drafterSidecar === null
                ? undefined
                : {
                    mmproj:
                      mmprojFile === null
                        ? undefined
                        : t('download-with-mmproj', mmprojFile),
                    drafter:
                      drafterSidecar === null
                        ? undefined
                        : t(
                            'download-with-drafter',
                            drafterSidecar.kind,
                            // The base name only: a folder means nothing to the
                            // reader (brief 50, 50.3).
                            fileBaseName(drafterSidecar.file),
                          ),
                  }
            }
            onSignIn={() => {
              signedInTo.current = 'folder'
              setAsking(true)
            }}
          />
        )}
        {copyRows.length > 0 && (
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
                copyRows.map((r) => ({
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
        {/* The actions come first (brief 50, 50.4): nothing moves under the
            pointer while the request runs. */}
        <div className="save-actions">
          <button
            type="submit"
            id="create-button"
            className="primary"
            aria-disabled={sent || undefined}
          >
            {source === 'hf' ? t('create-download') : t('create-button')}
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
