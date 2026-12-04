// The projector and the draft model of the model profile page's Assets card
// (fe/briefs/38-file-pickers.md, 38F): optional pickers, each a radio group with
// None first, over the same file combobox with Browse and, for the draft, the
// Hugging Face repo with Show quants and Search as the main model's. The
// projector and the draft read the folder through the main model's picker, so
// the page reads it once. The hook owns what a picker holds and what it sends;
// the page owns the save. Every text is in strings/en_US.json.
//
// Brief 40 (19c-Fa): with a Hugging Face main model the projector also offers
// From the model's repo, a Repo file list of the repo's projectors (the page
// reads them, once for both pickers). The draft's From the model's repo choice
// is shown here; its list and its save are 19c-Fb's.
import { useId, useState, type ReactNode } from 'react'
import { ChangedText, FieldError } from './Field.tsx'
import {
  ModelSourceFields,
  fileSize,
  useModelSource,
  type FolderOwner,
} from './ModelSource.tsx'
import { t } from './strings.ts'

export type OptionalKind = 'mmproj' | 'draft'

/** The picker's source: a file, a Hugging Face repo, the main model's repo (the
 * projector's and the draft's From the model's repo) or none. */
type Source = 'file' | 'hf' | 'repo' | null

type Slot = { model?: string; hf?: string; quants?: string; list?: string }

/** One `projectors` entry of the listing (40 F.3): its file, bytes and the
 * resolve URL the save takes back. */
export type RepoProjector = { file: string; size: number; url: string }

/** What the projector's From the model's repo reads from the page (40 F.4 to
 * F.6): the read's projectors (null until it answers), the file the main row
 * pairs (`sidecars.mmproj`), and the projector keys the page holds. */
export type ProjectorSide = {
  /** The repo id the listing is of ('' while none is read). */
  repo: string
  projectors: RepoProjector[] | null
  paired: string | null
  /** `mmproj-url` as saved, '' for none. */
  heldUrl: string
  /** Whether the page holds `no-mmproj = true`. */
  noMmproj: boolean
}

/** The picker's alert: `list` puts it in the Repo file list, under its Read again. */
type AlertState = { text: string; signIn: boolean; list?: boolean }

/** The keys a picker writes: the file's, and the Hugging Face repo's when the
 * picker has that choice. */
const KEYS = {
  mmproj: { file: 'mmproj', repo: null },
  draft: { file: 'model-draft', repo: 'hf-repo-draft' },
} as const

/** The source a saved projector means (40 F.4, section 1.5): a URL, then a file,
 * then `no-mmproj`, then a repo main model's own projector. */
function savedProjectorSource(
  side: ProjectorSide,
  file: string,
  mainRepo: boolean,
): Source {
  if (side.heldUrl !== '') return 'repo'
  if (file !== '') return 'file'
  if (side.noMmproj) return null
  return mainRepo ? 'repo' : null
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
  /** Whether the main model's source, as edited, is a Hugging Face repo. */
  mainRepo: boolean
  /** The projector's own side (the projector picker only). */
  projector?: ProjectorSide
  /** Whether the card is open: the file choice then wants the folder. */
  open: boolean
  onSession: (to: 'folder' | 'quants') => void
  openSignIn: () => void
}) {
  const { kind, parent, savedFile, savedRepo, mainRepo, projector } = a
  const keys = KEYS[kind]
  const baseId = useId()
  const ids = {
    file: `${baseId}-file`,
    list: `${baseId}-list`,
    hf: `${baseId}-hf`,
    show: `${baseId}-show`,
    quant: `${baseId}-quant`,
  }
  const savedKind: Source =
    kind === 'mmproj' && projector !== undefined
      ? savedProjectorSource(projector, savedFile, mainRepo)
      : savedFile !== ''
        ? 'file'
        : savedRepo !== ''
          ? 'hf'
          : null
  const [source, setSource] = useState<Source>(savedKind)
  // A picker the visitor has not changed follows the saved source, so a switch
  // of the main model's source re-derives it with no changed mark (40 F.4).
  const [followed, setFollowed] = useState<Source>(savedKind)
  if (followed !== savedKind) {
    setFollowed(savedKind)
    if (source === followed) setSource(savedKind)
  }
  // 40 F.4a: a held URL under a main model that is a file shows None, changed
  // (the save drops the URL); back on the repo, the saved row, unchanged.
  const holdsUrl =
    kind === 'mmproj' && projector !== undefined && projector.heldUrl !== ''
  const [seenMain, setSeenMain] = useState(mainRepo)
  // Whether the None above was the switch's own, not the visitor's: only that
  // one comes back with the repo (40 F.4a, round 6).
  const [forcedNone, setForcedNone] = useState(false)
  if (seenMain !== mainRepo) {
    setSeenMain(mainRepo)
    if (holdsUrl && !mainRepo && source === savedKind) {
      setSource(null)
      setForcedNone(true)
    } else if (holdsUrl && mainRepo && source === null && forcedNone) {
      setSource(savedKind)
      setForcedNone(false)
    }
  }
  // The projector row the visitor picked; undefined: the row the saved values
  // and the listing give (40 F.4, F.5).
  // The pick names the repo id of the list it was made in: a pick under another
  // repo is no pick of this one (40 F.4, round 6).
  const [pickedUrl, setPickedUrl] = useState<
    { url: string; repo: string } | undefined
  >(undefined)
  const [touched, setTouched] = useState({ file: false, hf: false })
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
      onEdit: (which) => setTouched((prev) => ({ ...prev, [which]: true })),
    },
    a.open && source === 'file',
    { text: savedFile, hfText: savedRepo },
    { kind, parent },
  )
  const projectors = projector?.projectors ?? null
  /** The row the saved values name, or the listing's default (40 F.4). */
  const derivedUrl: string | null =
    projectors === null || projector === undefined
      ? null
      : projector.heldUrl !== ''
        ? (projectors.find((p) => p.url === projector.heldUrl)?.url ?? null)
        : (projectors.find((p) => p.file === projector.paired)?.url ?? null)
  const listRepo = projector?.repo ?? ''
  const checkedUrl: string | null =
    pickedUrl === undefined
      ? derivedUrl
      : pickedUrl.repo !== listRepo
        ? derivedUrl
        : projectors?.some((p) => p.url === pickedUrl.url)
          ? pickedUrl.url
          : null
  const sameQuant = ctl.hfPick !== null && ctl.hfPick['hf-repo'] === savedRepo
  // The draft's From the model's repo has no list or save yet (19c-Fb).
  const dirty =
    kind === 'draft' && source === 'repo'
      ? false
      : source !== savedKind ||
        (source === 'file'
          ? touched.file && ctl.picked !== savedFile
          : source === 'hf'
            ? touched.hf && !sameQuant
            : source === 'repo'
              ? // A pick made under another repo still differs from the saved
                // row, whatever row the new list checks (40 F.2, round 7).
                pickedUrl !== undefined &&
                (pickedUrl.repo !== listRepo || checkedUrl !== derivedUrl)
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
  /** The row the saved `mmproj-url` names is not in the listing (40 F.4). */
  const urlKept =
    projectors !== null &&
    projector !== undefined &&
    projector.heldUrl !== '' &&
    derivedUrl === null

  /** The file and the repo as edited (a field not edited holds the saved
   * value): what the page's gates read. */
  const file =
    source === 'file'
      ? touched.file
        ? ctl.picked
        : savedFile
      : source === 'repo'
        ? (checkedUrl ?? '')
        : ''
  const repo =
    source === 'hf'
      ? touched.hf
        ? (ctl.hfPick?.['hf-repo'] ?? '')
        : savedRepo
      : ''

  /** The keys a save sends (38 F.6): only while the picker is dirty; None and a
   * switch of the source send the key left behind empty. A projector's From the
   * model's repo sends its `mmproj-url`, never `mmproj` (the bff writes it). */
  function changes(): Record<string, string | null> {
    const out: Record<string, string | null> = {}
    if (!dirty) return out
    const held = projector?.heldUrl ?? ''
    const noMmproj = projector?.noMmproj ?? false
    if (source === null) {
      if (projector !== undefined) {
        if (mainRepo) out['no-mmproj'] = 'true'
        // A URL is dropped alone: the bff clears the bound `mmproj` (40 F.4a).
        if (held !== '') out['mmproj-url'] = null
        else if (savedFile !== '') out[keys.file] = null
      } else {
        if (savedFile !== '') out[keys.file] = null
        if (keys.repo !== null && savedRepo !== '') out[keys.repo] = null
      }
    } else if (source === 'file' && ctl.picked !== '') {
      out[keys.file] = ctl.picked
      if (keys.repo !== null && savedRepo !== '') out[keys.repo] = null
      if (projector !== undefined) {
        if (held !== '') out['mmproj-url'] = null
        if (noMmproj) out['no-mmproj'] = null
      }
    } else if (source === 'repo' && projector !== undefined) {
      if (checkedUrl !== null) out['mmproj-url'] = checkedUrl
      if (noMmproj) out['no-mmproj'] = null
    } else if (source === 'hf' && ctl.hfPick !== null && keys.repo !== null) {
      out[keys.repo] = ctl.hfPick['hf-repo']
      if (savedFile !== '') out[keys.file] = null
    }
    return out
  }

  /** What Save says of a dirty picker with nothing picked (22 E.5, 40 F.6). */
  function marks(): Slot {
    const out: Slot = {}
    if (dirty && source === 'file' && ctl.picked === '')
      out.model = t('field-error-pick-file')
    if (dirty && source === 'hf' && ctl.hfPick === null)
      out.hf = t('field-error-pick-quant')
    if (
      dirty &&
      source === 'repo' &&
      checkedUrl === null &&
      projectors !== null
    )
      out.list = t('field-error-pick-file')
    return out
  }

  /** The id of the radio that is checked now, the one a refusal focuses. */
  function checkedId(): string {
    if (source === 'repo' && projectors !== null && checkedUrl !== null) {
      const at = projectors.findIndex((p) => p.url === checkedUrl)
      if (at >= 0) return `${ids.file}-row-${at}`
    }
    return radioId(ids, source)
  }

  /** The picker as the page last saved it. */
  function reset() {
    setSource(savedKind)
    setForcedNone(false)
    setPickedUrl(undefined)
    setTouched({ file: false, hf: false })
    setErrors({})
    setStatus('')
    setAlert(null)
    ctl.reset({ text: savedFile, hfText: savedRepo })
    if (listedSaved) ctl.setPicked(savedFile)
  }

  /** The file of a held projector URL that a file main model drops (40 F.4a). */
  const dropped =
    holdsUrl && !mainRepo && source === null
      ? (projector?.heldUrl.split('/').pop() ?? '')
      : null

  return {
    kind,
    ids,
    ctl,
    source,
    mainRepo,
    dropped,
    projectors,
    urlKept,
    heldUrl: projector?.heldUrl ?? '',
    checkedUrl,
    pickUrl: (url: string) => setPickedUrl({ url, repo: listRepo }),
    choose: (next: Source) => {
      ctl.invalidate()
      setForcedNone(false)
      setSource(next)
      setPickedUrl(undefined)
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
    checkedId,
    reset,
    /** A save landed: what was sent is the saved value now. */
    saved: () => {
      setTouched({ file: false, hf: false })
      setErrors({})
      setPickedUrl(undefined)
    },
  }
}

export type OptionalPicker = ReturnType<typeof useOptionalPicker>

/** The projector's Repo file list (40 F.3, F.6): one radio per projector of the
 * repo, the default one marked, with the lines a read without a usable list
 * gives. Nothing shows while the read runs (the picker's status line says so).
 * `typed`: the main repo is edited and not read yet (40 F.2 round 4). */
export function RepoFileList({
  picker,
  label,
  repo,
  state,
  paired,
  onRead,
  openSignIn,
}: {
  picker: OptionalPicker
  /** The picker's name, the legend's hidden words before Repo file. */
  label: string
  /** The repo id, for the line of a repo with no projector. */
  repo: string
  /** The read's answer: null while it runs or has not begun. */
  state: 'ready' | 'failed' | 'typed' | null
  paired: string | null
  onRead: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const { ids, projectors } = picker
  if (state === null) return null
  const alert = picker.alert?.list === true ? picker.alert : null
  // Hidden unless From the model's repo is checked, as the quants list is; a
  // failed read's alert stays in view whichever choice is checked.
  const hidden = picker.source !== 'repo' && alert === null
  if (state === 'typed')
    return (
      <div hidden={hidden} className="field hf-quants">
        <div className="field-control">
          <p className="muted">{t('mmproj-repo-show-quants')}</p>
        </div>
      </div>
    )
  if (state === 'failed')
    return (
      <div hidden={hidden} className="field hf-quants">
        <div className="field-control">
          {alert !== null && (
            <p role="alert" className="save-alert">
              {alert.text}
            </p>
          )}
          {alert?.signIn === true && (
            <button
              type="button"
              id={`${ids.hf}-sign-in`}
              className="secondary"
              onClick={openSignIn}
            >
              {t('session-sign-in')}
            </button>
          )}
          <button type="button" className="secondary" onClick={onRead}>
            {t('read-again')}
          </button>
        </div>
      </div>
    )
  if (projectors === null) return null
  if (projectors.length === 0)
    return (
      <div hidden={hidden} className="field hf-quants">
        <div className="field-control">
          <p className="muted">{t('mmproj-repo-empty', repo)}</p>
        </div>
      </div>
    )
  const kept = picker.urlKept ? `${ids.file}-list-kept` : undefined
  const unpaired =
    picker.checkedUrl === null &&
    !picker.urlKept &&
    !projectors.some((p) => p.file === paired)
      ? `${ids.file}-list-unpaired`
      : undefined
  const error =
    picker.errors.list !== undefined ? `${ids.file}-list-error` : undefined
  const described = [kept, unpaired, error].filter((id) => id !== undefined)
  return (
    <fieldset
      className="field hf-quants"
      hidden={hidden}
      aria-describedby={described.length > 0 ? described.join(' ') : undefined}
    >
      <legend>
        <span className="visually-hidden">{label}</span>{' '}
        <span className="field-label">{t('model-profile-repo-file')}</span>
      </legend>
      <div className="field-control">
        {projectors.map((p, at) => (
          <label key={p.url}>
            <input
              type="radio"
              id={`${ids.file}-row-${at}`}
              name={`${ids.file}-list`}
              checked={picker.checkedUrl === p.url}
              onChange={() => picker.pickUrl(p.url)}
            />
            {`${p.file}, ${fileSize(p.size)}${p.file === paired ? `, ${t('hf-quant-default')}` : ''}`}
          </label>
        ))}
        {kept !== undefined && (
          <p id={kept} className="muted">
            {t('mmproj-url-kept', picker.heldUrl)}
          </p>
        )}
        {unpaired !== undefined && (
          <p id={unpaired} className="muted">
            {t('mmproj-repo-unpaired')}
          </p>
        )}
      </div>
      {error !== undefined && picker.errors.list !== undefined && (
        <FieldError id={error} text={picker.errors.list} />
      )}
    </fieldset>
  )
}

/** The picker's radio group and fields. `repoList` is the Repo file list of
 * the projector (40 F.3), placed where a note of the host's sits. */
export function OptionalPickerView({
  picker,
  label,
  fileLabel,
  fileWords,
  hfLabel,
  hfWords,
  repoList,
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
  repoList?: ReactNode
  /** The folder's Sign in. */
  onSignIn: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const { ctl, ids, source } = picker
  const hasHf = picker.kind === 'draft'
  const radio = (value: Source, text: string) => (
    <label>
      <input
        type="radio"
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
            picker.dropped !== null ? `${ids.file}-dropped` : undefined,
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
          {picker.mainRepo && radio('repo', t('model-source-from-repo'))}
          {radio(
            'file',
            picker.kind === 'mmproj'
              ? t('model-source-mmproj-file')
              : t('model-source-file'),
          )}
          {hasHf && radio('hf', t('model-source-hf'))}
          {picker.dropped !== null && (
            <p id={`${ids.file}-dropped`} className="muted after-radios">
              {t('mmproj-url-dropped', picker.dropped)}
            </p>
          )}
        </div>
        {picker.dirty && <ChangedText id={ids.file} />}
      </fieldset>
      {repoList}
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
