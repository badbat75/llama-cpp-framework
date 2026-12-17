// The projector and the draft model of the model profile page's Assets card
// (fe/briefs/38-file-pickers.md, 38F): optional pickers, each a radio group
// with None first, over the same file combobox with Browse. Brief 49 (CM7e)
// took the Hugging Face choices away from the page: the projector offers
// exactly None and A projector file, the draft exactly None and A model file
// (drafters only, as before), both read from the models folder. A saved
// mmproj-url or hf-repo-draft checks None and shows a muted line under the
// radios; every save sends null for the held key, and a picked file is sent
// with the same nulls. The hook owns what a picker holds and what it sends;
// the page owns the save. Every text is in strings/en_US.json.
import { useContext, useId, useState } from 'react'
import {
  ChangedText,
  ElsewhereLine,
  FieldsOff,
  type ElsewhereProp,
} from './Field.tsx'
import {
  ModelSourceFields,
  drafterKindOf,
  fileBaseName,
  useModelSource,
  type FolderOwner,
} from './ModelSource.tsx'
import { t } from './strings.ts'

export type OptionalKind = 'mmproj' | 'draft'

/** The picker's source: a file, the model's own MTP head (the draft picker
 * only, brief 100), or none (brief 49, 49.2). */
type Source = 'file' | 'mtp' | null

type Slot = { model?: string; hf?: string; quants?: string; list?: string }

/** What the draft picker holds from the page (40 F.9 to F.11): the spec-type
 * the page holds. */
export type DraftSide = {
  held: string
}

/** What the projector picker holds from the page (40 F.4 to F.6): the
 * download keys the read still holds. */
export type ProjectorSide = {
  /** `mmproj-url` as saved, '' for none. */
  heldUrl: string
  /** Whether the page holds `no-mmproj = true`. */
  noMmproj: boolean
}

/** The picker's alert: `list` puts it in the Repo file list, under its Read again. */
type AlertState = { text: string; signIn: boolean; list?: boolean }

/** The keys a picker writes: the file's, and the Hugging Face repo's for the
 * draft, which every save sends null while the document holds one (49.8). */
const KEYS = {
  mmproj: { file: 'mmproj', repo: null },
  draft: { file: 'model-draft', repo: 'hf-repo-draft' },
} as const

/** The entries of a spec-type value (`draft-mtp,ngram-mod`). */
function specEntries(specType: string): string[] {
  return specType
    .split(',')
    .map((entry) => entry.trim())
    .filter((entry) => entry !== '')
}

/** The spec-type with its draft entries replaced by `draft` (first, the n-gram
 * entries after it in their order, `none` dropped), or removed when `draft` is
 * null (40 F.11: a held same-repo file leaves). */
function specWith(held: string, draft: string | null): string {
  const rest = specEntries(held).filter((e) => !e.startsWith('draft-'))
  return (
    draft === null ? rest : [draft, ...rest.filter((e) => e !== 'none')]
  ).join(',')
}

/** The radio's id: the group's name and the choice, so the page can focus it. */
export function radioId(ids: { file: string }, source: Source): string {
  return `${ids.file}-${source ?? 'none'}`
}

export function useOptionalPicker(a: {
  kind: OptionalKind
  parent: FolderOwner
  /** The saved values: the file's path and the repo's text, empty for none. */
  savedFile: string
  savedRepo: string
  /** The projector's own side (the projector picker only). */
  projector?: ProjectorSide
  /** The draft's own side (the draft picker only). */
  list?: DraftSide
  /** Whether the model file embeds MTP heads, so the MTP radio is offered
   *  (the draft picker only, brief 100, 100.3). */
  offerMtp?: boolean
  /** Whether the card is open: the file choice then wants the folder. */
  open: boolean
  onSession: (to: 'folder' | 'quants') => void
  openSignIn: () => void
}) {
  const { kind, parent, savedFile, savedRepo, projector, list } = a
  const offerMtp = kind === 'draft' && a.offerMtp === true
  const keys = KEYS[kind]
  const baseId = useId()
  const ids = {
    file: `${baseId}-file`,
    list: `${baseId}-list`,
    hf: `${baseId}-hf`,
    show: `${baseId}-show`,
    quant: `${baseId}-quant`,
  }
  // 49.2: the source is a file or none; a held download key (mmproj-url,
  // hf-repo-draft) checks None, its line under the radios says so (49.6,
  // 49.7), and every save sends the key null (49.8).
  // 100.4: a spec-type naming the model's own head, with no drafter file and
  // no repo, is the saved MTP source, once the model is known to have heads.
  const savedMtp =
    offerMtp &&
    savedRepo === '' &&
    specEntries(list?.held ?? '').includes('draft-mtp')
  const savedKind: Source = savedFile !== '' ? 'file' : savedMtp ? 'mtp' : null
  const [source, setSource] = useState<Source>(savedKind)
  // A picker the visitor has not changed follows the saved source, so a switch
  // of the saved values re-derives it with no changed mark (40 F.4).
  const [followed, setFollowed] = useState<Source>(savedKind)
  if (followed !== savedKind) {
    setFollowed(savedKind)
    if (source === followed) setSource(savedKind)
  }
  const [touched, setTouched] = useState({ file: false })
  const [errors, setErrors] = useState<Slot>({})
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<AlertState | null>(null)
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
      onEdit: (which) => {
        if (which === 'file') setTouched((prev) => ({ ...prev, file: true }))
      },
    },
    a.open && source === 'file',
    { text: savedFile },
    { kind, parent },
  )
  const listedSaved =
    ctl.folder.state === 'ready' &&
    ctl.folder.rows.some((r) => r.path === savedFile)
  const fileKept =
    !touched.file &&
    savedFile !== '' &&
    !listedSaved &&
    ctl.folder.state !== 'loading'
  /** A saved plain draft the page no longer offers (brief 46, 46.9), of a saved
   * file source only: kept under the file choice, its line names it as a plain
   * model in place of the kept value's, and nothing about it is a change. */
  const plainDraftKept =
    kind === 'draft' &&
    source === 'file' &&
    savedKind === 'file' &&
    !touched.file &&
    savedFile !== '' &&
    drafterKindOf(fileBaseName(savedFile)) === null
  /** The muted line under the radios (49.6, 49.7): a download key the profile
   * still holds, which every save drops. */
  const downloadDropped =
    kind === 'mmproj' && projector !== undefined && projector.heldUrl !== ''
      ? t('mmproj-download-dropped', projector.heldUrl)
      : kind === 'draft' && savedRepo !== ''
        ? t('draft-download-dropped', savedRepo)
        : null

  const dirty =
    source !== savedKind ||
    (source === 'file' && touched.file && ctl.picked !== savedFile)

  /** The file as edited (a field not edited holds the saved value): what the
   * page's gates read. */
  const file = source === 'file' ? (touched.file ? ctl.picked : savedFile) : ''
  /** The repo the picker holds: a held hf-repo-draft reads as its own while
   * None is checked, and every save sends it null (49.8). */
  const repo = source === null ? savedRepo : ''

  /** The keys a save sends (38 F.6, 49.8): every save drops the download keys
   * the document holds, whether the picker is dirty or not; a None and a file
   * pick send the keys left behind null, and a pick is sent with the same
   * nulls. */
  function changes(): Record<string, string | null> {
    const out: Record<string, string | null> = {}
    const held = projector?.heldUrl ?? ''
    const noMmproj = projector?.noMmproj ?? false
    if (held !== '') out['mmproj-url'] = null
    if (keys.repo !== null && savedRepo !== '') {
      out[keys.repo] = null
      if (savedFile !== '') out[keys.file] = null
    }
    if (!dirty) return out
    if (source !== 'file') {
      if (savedFile !== '') out[keys.file] = null
    } else if (source === 'file' && ctl.picked !== '') {
      out[keys.file] = ctl.picked
      if (projector !== undefined && noMmproj) out['no-mmproj'] = null
    }
    const spec = specEdited()
    if (spec !== undefined) out['spec-type'] = spec
    return out
  }

  /** The spec-type the draft's choice gives, as edited (40 F.11, F.12, 49.8):
   * the held value with a folder drafter's own entry once the visitor picks
   * one (brief 46, 46.6), or without its draft entries when a held
   * hf-repo-draft leaves, when the draft leaves for None, or when a held
   * same-repo file leaves; undefined when it is the held value. The gates read
   * it whether or not the picker is dirty. */
  function specEdited(): string | null | undefined {
    if (list === undefined) return undefined
    // 100.8: the MTP head writes draft-mtp first; the held drafter file and
    // repo leave with it (their keys are nulled by changes()).
    if (source === 'mtp') {
      if (savedKind === 'mtp') return undefined
      const spec = specWith(list.held, 'draft-mtp')
      return spec === list.held ? undefined : spec
    }
    // A folder drafter the visitor picked runs as draft-<kind> (46.6): only an
    // edit composes it, a held file the page did not touch stays as it is.
    if (source === 'file' && touched.file && ctl.picked !== '') {
      const kind = drafterKindOf(fileBaseName(ctl.picked))
      if (kind === null) return undefined
      const spec = specWith(list.held, `draft-${kind}`)
      return spec === list.held ? undefined : spec
    }
    // 49.8: a held hf-repo-draft leaves with every save, and the draft entries
    // leave with it (40 F.12); a draft that leaves for None drops them too
    // (brief 46, 46.7).
    if (savedRepo !== '' || (source === null && savedKind !== null)) {
      const rest = specWith(list.held, null)
      if (rest === list.held) return undefined
      return rest === '' ? null : rest
    }
    return undefined
  }

  /** What Save says of a dirty picker with nothing picked (22 E.5): the file
   * choice with no file picked. */
  function marks(): Slot {
    const out: Slot = {}
    if (dirty && source === 'file' && ctl.picked === '')
      out.model = t('field-error-pick-file')
    return out
  }

  /** The picker as the page last saved it. */
  function reset() {
    setSource(savedKind)
    setTouched({ file: false })
    setErrors({})
    setStatus('')
    setAlert(null)
    ctl.reset({ text: savedFile })
    if (listedSaved) ctl.setPicked(savedFile)
  }

  return {
    kind,
    ids,
    ctl,
    source,
    offerMtp,
    /** The muted line under the radios (49.6, 49.7), null when none holds. */
    downloadDropped,
    savedKind,
    /** The kept plain draft's line (46.9), null when the rule does not hold. */
    plainDraftNote: plainDraftKept
      ? t('draft-plain-kept', fileBaseName(savedFile))
      : null,
    errors,
    setErrors,
    status,
    setStatus,
    alert,
    setAlert,
    dirty,
    fileKept,
    file,
    repo,
    changes,
    specEdited,
    marks,
    /** The id of the radio that is checked now, the one a refusal focuses. */
    checkedId: () => radioId(ids, source),
    reset,
    choose: (next: Source) => {
      ctl.invalidate()
      setSource(next)
      ctl.dropGated()
    },
    /** A save landed: what was sent is the saved value now. */
    saved: () => {
      setTouched({ file: false })
      setErrors({})
    },
  }
}

export type OptionalPicker = ReturnType<typeof useOptionalPicker>

/** The picker's radio group and fields: None and the file choice, the held
 * download key's line under the radios (49.6, 49.7), and the file field. */
export function OptionalPickerView({
  picker,
  label,
  fileLabel,
  fileWords,
  elsewhere,
  onSignIn,
  openSignIn,
}: {
  picker: OptionalPicker
  /** The legend: the question the choices answer. */
  label: string
  /** The file field's name, and its visible words when they differ (39 DL1.1). */
  fileLabel: string
  fileWords?: string
  /** The line a key of the picker changed elsewhere (40 F.13, F.14). */
  elsewhere?: ElsewhereProp
  /** The folder's Sign in. */
  onSignIn: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const off = useContext(FieldsOff)
  const { ctl, ids, source } = picker
  // The line names the picker and sits in the field of the checked choice
  // (40 F.13, F.14): None in this group, the file field of ModelSourceFields.
  const inline = elsewhere === undefined ? undefined : { ...elsewhere, label }
  const radio = (value: Source, text: string) => (
    <label>
      <input
        type="radio"
        disabled={off}
        id={radioId(ids, value)}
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
        aria-describedby={
          [
            picker.dirty ? `${ids.file}-changed` : undefined,
            picker.offerMtp ? `${ids.file}-mtp-hint` : undefined,
            elsewhere?.id,
            picker.downloadDropped !== null ? `${ids.file}-dropped` : undefined,
          ]
            .filter((id) => id !== undefined)
            .join(' ') || undefined
        }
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
          {picker.offerMtp && radio('mtp', t('model-source-mtp'))}
          {picker.offerMtp && (
            <p id={`${ids.file}-mtp-hint`} className="muted after-radios">
              {t('draft-mtp-hint')}
            </p>
          )}
          {picker.downloadDropped !== null && (
            <p id={`${ids.file}-dropped`} className="muted after-radios">
              {picker.downloadDropped}
            </p>
          )}
          {inline !== undefined && source === null && (
            <ElsewhereLine
              label={label}
              elsewhere={inline}
              className="after-radios"
            />
          )}
        </div>
        {picker.dirty && <ChangedText id={ids.file} />}
      </fieldset>
      <ModelSourceFields
        ctl={ctl}
        source={source === 'file' ? 'file' : null}
        errors={picker.errors}
        fileNote={
          picker.plainDraftNote ??
          (picker.fileKept ? t('model-file-kept') : undefined)
        }
        hideCount={picker.fileKept && ctl.folder.state === 'ready'}
        elsewhere={source === 'file' ? inline : undefined}
        onSignIn={onSignIn}
        fileLabel={fileLabel}
        fileWords={fileWords}
        noHf
        about={false}
      />
      <p role="status" className="save-status" aria-live="polite">
        {picker.status}
      </p>
      {picker.alert !== null && picker.alert.list !== true && (
        <p role="alert" className="save-alert">
          {picker.alert.text}
        </p>
      )}
      {picker.alert?.signIn === true && picker.alert.list !== true && (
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
