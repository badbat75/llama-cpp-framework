// The projector and the draft model of the model profile page's Assets card
// (fe/briefs/38-file-pickers.md, 38F): optional pickers, each a radio group with
// None first, over the same file combobox with Browse and, for the draft, the
// Hugging Face repo with Show quants and Search as the main model's. The
// projector and the draft read the folder through the main model's picker, so
// the page reads it once. The hook owns what a picker holds and what it sends;
// the page owns the save. Every text is in strings/en_US.json.
import { useId, useState, type ReactNode } from 'react'
import { ChangedText } from './Field.tsx'
import {
  ModelSourceFields,
  useModelSource,
  type FolderOwner,
} from './ModelSource.tsx'
import { t } from './strings.ts'

export type OptionalKind = 'mmproj' | 'draft'

type Slot = { model?: string; hf?: string; quants?: string }

/** The keys a picker writes: the file's, and the Hugging Face repo's when the
 * picker has that choice. */
const KEYS = {
  mmproj: { file: 'mmproj', repo: null },
  draft: { file: 'model-draft', repo: 'hf-repo-draft' },
} as const

export function useOptionalPicker(a: {
  kind: OptionalKind
  parent: FolderOwner
  /** The saved values: the file's path and the repo's text, empty for none. */
  savedFile: string
  savedRepo: string
  /** Whether the card is open: the file choice then wants the folder. */
  open: boolean
  onSession: (to: 'folder' | 'quants') => void
  openSignIn: () => void
}) {
  const { kind, parent, savedFile, savedRepo } = a
  const keys = KEYS[kind]
  const baseId = useId()
  const ids = {
    file: `${baseId}-file`,
    list: `${baseId}-list`,
    hf: `${baseId}-hf`,
    show: `${baseId}-show`,
    quant: `${baseId}-quant`,
  }
  const savedKind: 'file' | 'hf' | null =
    savedFile !== '' ? 'file' : savedRepo !== '' ? 'hf' : null
  const [source, setSource] = useState<'file' | 'hf' | null>(savedKind)
  const [touched, setTouched] = useState({ file: false, hf: false })
  const [errors, setErrors] = useState<Slot>({})
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const ctl = useModelSource(
    ids,
    {
      setError: (key, text) =>
        setErrors((prev) =>
          text === undefined && prev[key] === undefined
            ? prev
            : { ...prev, [key]: text },
        ),
      setStatus,
      setAlert,
      onSession: a.onSession,
      openSignIn: a.openSignIn,
      onEdit: (which) => setTouched((prev) => ({ ...prev, [which]: true })),
    },
    a.open && source === 'file',
    { text: savedFile, hfText: savedRepo },
    { kind, parent },
  )
  const sameQuant = ctl.hfPick !== null && ctl.hfPick['hf-repo'] === savedRepo
  const dirty =
    source !== savedKind ||
    (source === 'file'
      ? touched.file && ctl.picked !== savedFile
      : source === 'hf'
        ? touched.hf && !sameQuant
        : false)
  const listedSaved =
    ctl.folder.state === 'ready' &&
    ctl.folder.rows.some((r) => r.path === savedFile)
  const fileKept =
    !touched.file &&
    savedFile !== '' &&
    !listedSaved &&
    ctl.folder.state !== 'loading'
  const hfKept = !touched.hf && savedRepo !== '' && ctl.quants === null

  /** The file and the repo as edited (a field not edited holds the saved
   * value): what the page's gates read. */
  const file = source === 'file' ? (touched.file ? ctl.picked : savedFile) : ''
  const repo =
    source === 'hf'
      ? touched.hf
        ? (ctl.hfPick?.['hf-repo'] ?? '')
        : savedRepo
      : ''

  /** The keys a save sends (38 F.6): only while the picker is dirty; None and a
   * switch of the source send the key left behind empty. */
  function changes(): Record<string, string | null> {
    const out: Record<string, string | null> = {}
    if (!dirty) return out
    if (source === null) {
      if (savedFile !== '') out[keys.file] = null
      if (keys.repo !== null && savedRepo !== '') out[keys.repo] = null
    } else if (source === 'file' && ctl.picked !== '') {
      out[keys.file] = ctl.picked
      if (keys.repo !== null && savedRepo !== '') out[keys.repo] = null
    } else if (source === 'hf' && ctl.hfPick !== null && keys.repo !== null) {
      out[keys.repo] = ctl.hfPick['hf-repo']
      if (savedFile !== '') out[keys.file] = null
    }
    return out
  }

  /** What Save says of a dirty picker with nothing picked (22 E.5). */
  function marks(): Slot {
    const out: Slot = {}
    if (dirty && source === 'file' && ctl.picked === '')
      out.model = t('field-error-pick-file')
    if (dirty && source === 'hf' && ctl.hfPick === null)
      out.hf = t('field-error-pick-quant')
    return out
  }

  /** The picker as the page last saved it. */
  function reset() {
    setSource(savedKind)
    setTouched({ file: false, hf: false })
    setErrors({})
    setStatus('')
    setAlert(null)
    ctl.reset({ text: savedFile, hfText: savedRepo })
    if (listedSaved) ctl.setPicked(savedFile)
  }

  return {
    kind,
    ids,
    ctl,
    source,
    choose: (next: 'file' | 'hf' | null) => {
      ctl.invalidate()
      setSource(next)
      ctl.dropGated()
    },
    errors,
    setErrors,
    status,
    setStatus,
    alert,
    setAlert,
    dirty,
    fileKept,
    hfKept,
    file,
    repo,
    changes,
    marks,
    reset,
    /** A save landed: what was sent is the saved value now. */
    saved: () => {
      setTouched({ file: false, hf: false })
      setErrors({})
    },
  }
}

export type OptionalPicker = ReturnType<typeof useOptionalPicker>

/** The picker's radio group and fields. `note` is a line of the host's between
 * the choices and the fields. */
export function OptionalPickerView({
  picker,
  label,
  fileLabel,
  fileWords,
  hfLabel,
  hfWords,
  note,
  onSignIn,
  openSignIn,
}: {
  picker: OptionalPicker
  /** The legend: the question the choices answer. */
  label: string
  /** The file field's name, and its visible words when they differ (39 DL1.1). */
  fileLabel: string
  fileWords?: string
  hfLabel?: string
  hfWords?: string
  note?: ReactNode
  /** The folder's Sign in. */
  onSignIn: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const { ctl, ids, source } = picker
  const hasHf = picker.kind === 'draft'
  const radio = (value: 'file' | 'hf' | null, text: string) => (
    <label>
      <input
        type="radio"
        name={`${ids.file}-source`}
        checked={source === value}
        onChange={() => picker.choose(value)}
      />
      {text}
    </label>
  )
  return (
    <div className={picker.dirty ? 'source-picker changed' : 'source-picker'}>
      <fieldset
        className="field"
        aria-labelledby={`${ids.file}-label`}
        aria-describedby={picker.dirty ? `${ids.file}-changed` : undefined}
      >
        <legend>
          <span className="field-label" id={`${ids.file}-label`}>
            {label}
          </span>
        </legend>
        <div className="field-control">
          {radio(null, t('model-source-none'))}
          {radio(
            'file',
            picker.kind === 'mmproj'
              ? t('model-source-mmproj-file')
              : t('model-source-file'),
          )}
          {hasHf && radio('hf', t('model-source-hf'))}
        </div>
        {picker.dirty && <ChangedText id={ids.file} />}
      </fieldset>
      {note}
      <ModelSourceFields
        ctl={ctl}
        source={source}
        errors={picker.errors}
        fileNote={picker.fileKept ? t('model-file-kept') : undefined}
        hfNote={picker.hfKept ? t('hf-repo-kept') : undefined}
        hideCount={picker.fileKept && ctl.folder.state === 'ready'}
        onSignIn={onSignIn}
        fileLabel={fileLabel}
        fileWords={fileWords}
        hfLabel={hfLabel}
        hfWords={hfWords}
        noHf={!hasHf}
        about={false}
      />
      <p role="status" className="save-status" aria-live="polite">
        {picker.status}
      </p>
      {picker.alert !== null && (
        <p role="alert" className="save-alert">
          {picker.alert.text}
        </p>
      )}
      {picker.alert?.signIn === true && (
        <button
          type="button"
          id={`${ids.hf}-sign-in`}
          className="secondary"
          onClick={openSignIn}
        >
          {t('session-sign-in')}
        </button>
      )}
    </div>
  )
}
