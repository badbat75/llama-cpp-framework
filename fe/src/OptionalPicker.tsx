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
// reads them, once for both pickers). Brief 40 (19c-Fb): the draft's From the
// model's repo lists the repo's drafters, and its save writes the repo draft
// (hf-repo-draft bare, model-draft the file, spec-type). Brief 46 (19e-A): the
// list holds the drafters only; a held plain model is kept as one last row.
import { useId, useState, type ReactNode } from 'react'
import {
  ChangedText,
  ElsewhereLine,
  FieldError,
  type ElsewhereProp,
} from './Field.tsx'
import {
  ModelSourceFields,
  drafterKindOf,
  fileBaseName,
  fileSize,
  useModelSource,
  type FolderOwner,
  type HfFile,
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

/** One `drafters` entry of the listing (40 F.9): a drafter llama.cpp runs, its
 * kind, the spec-type it writes and its bytes. */
export type RepoDrafter = {
  file: string
  kind: string
  specType: string
  shards: number
  size: number
  sha256: string
}

/** One row of a picker's Repo file list (40 F.3, F.9): the key the pick names,
 * its text, the row the main model pairs (`paired`), the main model's own row
 * (`disabled`) and the spec-type a draft row runs as. */
export type ListRow = {
  key: string
  text: string
  paired?: boolean
  disabled?: boolean
  /** The muted reason after the row's text (40 F.9: the main model's own row). */
  note?: string
  specType?: string
}

/** What a draft's From the model's repo reads from the page (40 F.9 to F.11):
 * the repo the list is of, its rows (null until read), the drafter the main row
 * pairs, whether the saved hf-repo-draft names the main model's repo, and the
 * spec-type the page holds. */
export type DraftSide = {
  repo: string
  rows: ListRow[] | null
  paired: string | null
  sameRepo: boolean
  held: string
}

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

/** The source a saved draft means (40 F.10): a repo with a same-repo main model
 * is From the model's repo, another repo is A Hugging Face repo, else a file. */
function savedDraftSource(
  sameRepo: boolean,
  file: string,
  repo: string,
): Source {
  if (repo !== '') return sameRepo ? 'repo' : 'hf'
  return file !== '' ? 'file' : null
}

/** The names llama.cpp's kinds are written as (40 F.9); an unknown kind is shown as the listing gives it. */
const KIND_NAMES: Record<string, string> = {
  mtp: 'MTP',
  dflash: 'DFlash',
  dspark: 'DSpark',
  eagle3: 'Eagle3',
}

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

/** The rows of a projector's Repo file list (40 F.3): one per projector, the
 * row the main model pairs marked. */
function projectorRows(
  projectors: RepoProjector[],
  paired: string | null,
): ListRow[] {
  return projectors.map((p) => ({
    key: p.url,
    text: `${p.file}, ${fileSize(p.size)}${p.file === paired ? `, ${t('hf-quant-default')}` : ''}`,
    paired: p.file === paired,
  }))
}

/** The rows of a draft's Repo file list (40 F.9): the drafters in the listing's
 * order, the row the main row pairs carrying llama.cpp's default, and one last
 * kept row when the saved draft names a plain model (brief 46, 46.2 and 46.10:
 * no model row is offered, a held one stays listed as it is). */
export function draftListRows(
  drafters: RepoDrafter[],
  files: HfFile[],
  paired: string | null,
  savedFile: string,
): ListRow[] {
  const parts = (shards: number) =>
    shards > 1 ? `, ${t('model-file-parts', String(shards))}` : ''
  const drafterRows = drafters.map((d): ListRow => ({
    key: d.file,
    text: `${t('draft-repo-drafter-row', KIND_NAMES[d.kind.toLowerCase()] ?? d.kind, d.file)}, ${fileSize(d.size)}${parts(d.shards)}${d.file === paired ? `, ${t('hf-quant-default')}` : ''}`,
    paired: d.file === paired,
    specType: d.specType,
  }))
  // A saved plain model (46.10): the row the listing holds for it with its tag
  // and size, the base name alone when the listing has no such file.
  if (savedFile === '' || drafterKindOf(savedFile) !== null) return drafterRows
  const listed = files.find((f) => f.file === savedFile)
  const listedFile = listed?.file
  return [
    ...drafterRows,
    {
      key: savedFile,
      text:
        listed === undefined || listedFile === undefined
          ? t('draft-repo-model-row', fileBaseName(savedFile))
          : `${t('draft-repo-model-row', listed.tag === '' ? listedFile : listed.tag)}, ${fileSize(listed.size)}${parts(listed.shards)}`,
      note: t('draft-repo-kept-row'),
    },
  ]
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
  /** The draft's own side (the draft picker only). */
  list?: DraftSide
  /** Whether the card is open: the file choice then wants the folder. */
  open: boolean
  onSession: (to: 'folder' | 'quants') => void
  openSignIn: () => void
}) {
  const { kind, parent, savedFile, savedRepo, mainRepo, projector, list } = a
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
      : kind === 'draft' && list !== undefined
        ? savedDraftSource(list.sameRepo && mainRepo, savedFile, savedRepo)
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
  // The row the visitor picked; undefined: the row the saved values and the
  // listing give (40 F.4, F.5, F.10). The pick names the repo id of the list it
  // was made in: a pick under another repo is no pick of this one (40 F.4,
  // round 6). A null key is none (a draft's From the model's repo with no
  // drafter the main row pairs, 40 F.9).
  const [pickedKey, setPickedKey] = useState<
    { key: string | null; repo: string } | undefined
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
  /** The Repo file list's rows: the projectors, or the draft's rows. */
  const projectors = projector?.projectors ?? null
  const rows: ListRow[] | null =
    kind === 'mmproj'
      ? projectors === null
        ? null
        : projectorRows(projectors, projector?.paired ?? null)
      : (list?.rows ?? null)
  const listRepo =
    kind === 'mmproj' ? (projector?.repo ?? '') : (list?.repo ?? '')
  const paired =
    kind === 'mmproj' ? (projector?.paired ?? null) : (list?.paired ?? null)
  /** The row the saved values name, or the listing's default (40 F.4, F.10). */
  const savedBare = savedRepo.replace(/:.*$/, '')
  const pairedRow =
    paired !== null && (rows?.some((r) => r.key === paired) ?? false)
      ? paired
      : null
  const derivedKey: string | null =
    kind === 'draft'
      ? // The saved repo's own draft file; any other repo's default is the
        // drafter the main row pairs (40 F.9, F.10).
        savedKind === 'repo' && listRepo === savedBare
        ? savedFile !== '' && (rows?.some((r) => r.key === savedFile) ?? false)
          ? savedFile
          : null
        : pairedRow
      : projectors === null || projector === undefined
        ? null
        : projector.heldUrl !== ''
          ? (projectors.find((p) => p.url === projector.heldUrl)?.url ?? null)
          : (projectors.find((p) => p.file === projector.paired)?.url ?? null)
  const checkedKey: string | null =
    pickedKey === undefined
      ? derivedKey
      : pickedKey.repo !== listRepo
        ? derivedKey
        : (rows?.some((r) => r.key === pickedKey.key) ?? false)
          ? pickedKey.key
          : null
  const sameQuant = ctl.hfPick !== null && ctl.hfPick['hf-repo'] === savedRepo
  const dirty =
    source !== savedKind ||
    (source === 'file'
      ? touched.file && ctl.picked !== savedFile
      : source === 'hf'
        ? touched.hf && !sameQuant
        : source === 'repo'
          ? // A pick made under another repo still differs from the saved
            // row, whatever row the new list checks (40 F.2, round 7).
            (pickedKey !== undefined &&
              (pickedKey.repo !== listRepo || checkedKey !== derivedKey)) ||
            // A draft's From the model's repo on another repo than the saved
            // one differs even unpicked: its default is the new repo's (40 F.11).
            (kind === 'draft' && listRepo !== '' && listRepo !== savedBare)
          : false)
  /** The draft's line for its saved repo (40 F.10): the same-repo draft with no
   * file, or another repo's kept file. */
  const draftLine: string | null =
    kind !== 'draft'
      ? null
      : savedKind === 'repo' &&
          savedFile === '' &&
          source === 'repo' &&
          checkedKey === null
        ? t('draft-repo-unfiled')
        : savedKind === 'hf' &&
            savedFile !== '' &&
            source === 'hf' &&
            !touched.hf
          ? t('draft-repo-file-kept', savedRepo.replace(/:.*$/, ''), savedFile)
          : null
  const listedSaved =
    ctl.folder.state === 'ready' &&
    ctl.folder.rows.some((r) => r.path === savedFile)
  const fileKept =
    !touched.file &&
    savedFile !== '' &&
    !listedSaved &&
    ctl.folder.state !== 'loading'
  const hfKept = !touched.hf && savedRepo !== '' && ctl.quants === null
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
  /** The row the saved `mmproj-url` names is not in the listing (40 F.4). */
  const urlKept =
    projectors !== null &&
    projector !== undefined &&
    projector.heldUrl !== '' &&
    derivedKey === null

  /** The file and the repo as edited (a field not edited holds the saved
   * value): what the page's gates read. */
  const file =
    source === 'file'
      ? touched.file
        ? ctl.picked
        : savedFile
      : source === 'repo'
        ? (checkedKey ?? '')
        : ''
  const repo =
    source === 'hf'
      ? touched.hf
        ? (ctl.hfPick?.['hf-repo'] ?? '')
        : savedRepo
      : source === 'repo' && kind === 'draft'
        ? listRepo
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
      if (checkedKey !== null) out['mmproj-url'] = checkedKey
      if (noMmproj) out['no-mmproj'] = null
    } else if (source === 'repo' && list !== undefined) {
      // A drafter or a model row of the repo (40 F.11): the bare repo, the file,
      // and the spec-type with its draft entry replaced.
      const row = rows?.find((r) => r.key === checkedKey)
      if (row !== undefined) {
        out['hf-repo-draft'] = listRepo
        out['model-draft'] = row.key
      }
    } else if (source === 'hf' && ctl.hfPick !== null && keys.repo !== null) {
      out[keys.repo] = ctl.hfPick['hf-repo']
      if (savedFile !== '') out[keys.file] = null
    }
    const spec = specEdited()
    if (spec !== undefined) out['spec-type'] = spec
    return out
  }

  /** The spec-type the draft's choice gives, as edited (40 F.11, F.12): the held
   * value with the checked row's draft entry, or with a folder drafter's own
   * entry once the visitor picks one (brief 46, 46.6), or without its draft
   * entries when the draft leaves for None or a held same-repo file leaves;
   * undefined when it is the held value. The gates read it whether or not the
   * picker is dirty. */
  function specEdited(): string | null | undefined {
    if (list === undefined) return undefined
    if (source === 'repo') {
      const row = rows?.find((r) => r.key === checkedKey)
      // The saved row is the file's choice: nothing to write, whatever the held
      // spec-type says (40 F.14: a Use this value on the saved row sends nothing).
      if (row === undefined || (savedKind === 'repo' && row.key === savedFile))
        return undefined
      const spec = specWith(list.held, row.specType ?? 'draft-simple')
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
    // A held draft leaves: None drops its entries too (brief 46, 46.7), as a
    // same-repo file does when the picker moves off the repo (40 F.11).
    if ((source === null && savedKind !== null) || savedKind === 'repo') {
      const rest = specWith(list.held, null)
      if (rest === list.held) return undefined
      return rest === '' ? null : rest
    }
    return undefined
  }

  /** What Save says of a dirty picker with nothing picked (22 E.5, 40 F.6): a
   * draft's repo list without a single drafter says there is none to pick
   * (brief 46, 46.3). */
  function marks(): Slot {
    const out: Slot = {}
    if (dirty && source === 'file' && ctl.picked === '')
      out.model = t('field-error-pick-file')
    if (dirty && source === 'hf' && ctl.hfPick === null)
      out.hf = t('field-error-pick-quant')
    if (dirty && source === 'repo' && checkedKey === null && rows !== null)
      out.list =
        kind === 'draft' && rows.length === 0
          ? t('field-error-no-drafter')
          : t('field-error-pick-file')
    return out
  }

  /** The id of the radio that is checked now, the one a refusal focuses. */
  function checkedId(): string {
    if (source === 'repo' && rows !== null && checkedKey !== null) {
      const at = rows.findIndex((r) => r.key === checkedKey)
      if (at >= 0) return `${ids.file}-row-${at}`
    }
    return radioId(ids, source)
  }

  /** The picker as the page last saved it. */
  function reset() {
    setSource(savedKind)
    setForcedNone(false)
    setPickedKey(undefined)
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
    rows,
    urlKept,
    heldUrl: projector?.heldUrl ?? '',
    savedKind,
    checkedKey,
    draftLine,
    /** Whether the draft's Repo file list shows its empty line (brief 46,
     * 46.3): From the model's repo checked over a read with no drafter. */
    listEmpty:
      kind === 'draft' &&
      source === 'repo' &&
      rows !== null &&
      rows.length === 0,
    pickKey: (key: string) => setPickedKey({ key, repo: listRepo }),
    choose: (next: Source) => {
      ctl.invalidate()
      setForcedNone(false)
      setSource(next)
      // The drafter the main row pairs is the pick once the list answered: a
      // pick kept across a rebase (40 F.13), never a key on an empty repo (40 F.9).
      setPickedKey(
        kind === 'draft' && next === 'repo' && rows !== null
          ? { key: derivedKey, repo: listRepo }
          : undefined,
      )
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
    /** The kept plain draft's line (46.9), null when the rule does not hold. */
    plainDraftNote: plainDraftKept
      ? t('draft-plain-kept', fileBaseName(savedFile))
      : null,
    file,
    repo,
    changes,
    specEdited,
    marks,
    checkedId,
    reset,
    /** A save landed: what was sent is the saved value now. */
    saved: () => {
      setTouched({ file: false, hf: false })
      setErrors({})
      setPickedKey(undefined)
    },
  }
}

export type OptionalPicker = ReturnType<typeof useOptionalPicker>

/** A picker's Repo file list (40 F.3, F.6, F.9): one radio per row of the
 * picker, the default one marked, with the lines a read without a usable list
 * gives. Nothing shows while the read runs (the picker's status line says so).
 * `typed`: the main repo is edited and not read yet (40 F.2 round 4). */
export function RepoFileList({
  picker,
  label,
  repo,
  state,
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
  onRead: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const { ids, rows } = picker
  if (state === null) return null
  // The draft's list is only in the page while From the model's repo is checked
  // (40 F.9), so one Read again is in view when the projector's is not.
  if (picker.kind === 'draft' && picker.source !== 'repo') return null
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
  if (rows === null) return null
  if (rows.length === 0) {
    if (picker.kind === 'mmproj')
      return (
        <div hidden={hidden} className="field hf-quants">
          <div className="field-control">
            <p className="muted">{t('mmproj-repo-empty', repo)}</p>
          </div>
        </div>
      )
    // A repo with no drafter (brief 46, 46.3): the empty line says so, and a
    // refusal reads under it, named by the group. The group names the line too.
    const noDrafter =
      picker.errors.list !== undefined ? `${ids.file}-list-error` : undefined
    return (
      <div hidden={hidden} className="field hf-quants">
        <div className="field-control">
          <p id={`${ids.file}-list-empty`} className="muted">
            {t('draft-repo-empty', repo)}
          </p>
        </div>
        {noDrafter !== undefined && picker.errors.list !== undefined && (
          <FieldError id={noDrafter} text={picker.errors.list} />
        )}
      </div>
    )
  }
  const kept = picker.urlKept ? `${ids.file}-list-kept` : undefined
  const unpaired =
    picker.kind === 'mmproj' &&
    picker.checkedKey === null &&
    !picker.urlKept &&
    !rows.some((r) => r.paired === true)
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
        {rows.map((r, at) => (
          <label key={r.key}>
            <input
              type="radio"
              id={`${ids.file}-row-${at}`}
              name={`${ids.file}-list`}
              checked={picker.checkedKey === r.key}
              disabled={r.disabled === true}
              onChange={() => picker.pickKey(r.key)}
            />
            <span>
              {r.text}
              {r.note !== undefined && (
                <span className="muted">{`, ${r.note}`}</span>
              )}
            </span>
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
  elsewhere,
  status,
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
  /** The line a key of the picker changed elsewhere (40 F.13, F.14). */
  elsewhere?: ElsewhereProp
  /** The status line's text when the host shows the repo's read (40 F.6), else the picker's. */
  status?: string
  /** The folder's Sign in. */
  onSignIn: () => void
  /** The alert's Sign in. */
  openSignIn: () => void
}) {
  const { ctl, ids, source } = picker
  const hasHf = picker.kind === 'draft'
  // The line names the picker and sits in the field of the checked choice
  // (40 F.13, F.14): None in this group, the file or the repo field of
  // ModelSourceFields, the rows of the list for From the model's repo.
  const inline = elsewhere === undefined ? undefined : { ...elsewhere, label }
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
            elsewhere?.id,
            picker.dropped !== null ? `${ids.file}-dropped` : undefined,
            picker.draftLine !== null ? `${ids.file}-draft-line` : undefined,
            // The repo list's empty line and a refusal on it name the group
            // too (brief 46, 46.3).
            picker.listEmpty ? `${ids.file}-list-empty` : undefined,
            picker.errors.list !== undefined
              ? `${ids.file}-list-error`
              : undefined,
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
          {picker.draftLine !== null && (
            <p id={`${ids.file}-draft-line`} className="muted after-radios">
              {picker.draftLine}
            </p>
          )}
          {inline !== undefined && (source === null || source === 'repo') && (
            <ElsewhereLine
              label={label}
              elsewhere={inline}
              className="after-radios"
            />
          )}
        </div>
        {picker.dirty && <ChangedText id={ids.file} />}
      </fieldset>
      {repoList}
      <ModelSourceFields
        ctl={ctl}
        source={source}
        errors={picker.errors}
        fileNote={
          picker.plainDraftNote ??
          (picker.fileKept ? t('model-file-kept') : undefined)
        }
        hfNote={picker.hfKept ? t('hf-repo-kept') : undefined}
        hideCount={picker.fileKept && ctl.folder.state === 'ready'}
        elsewhere={source === 'file' ? inline : undefined}
        hfElsewhere={source === 'hf' ? inline : undefined}
        onSignIn={onSignIn}
        fileLabel={fileLabel}
        fileWords={fileWords}
        hfLabel={hfLabel}
        hfWords={hfWords}
        noHf={!hasHf}
        about={false}
      />
      <p role="status" className="save-status" aria-live="polite">
        {status ?? picker.status}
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
