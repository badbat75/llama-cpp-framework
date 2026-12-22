// A model profile's page (#/profiles/model/<id>, signed in): the way back to
// the list, the id as the heading, and the model profile read once each time
// the page opens from GET /api/profiles/model/<id>/document (one document for every
// engine, brief 121), or the message saying why
// it is not there (fe/briefs/02-models.md, sections 2d.1 to 2d.4). Below the
// heading, the head's Used by row, the instance profiles that list the model (brief 22,
// IP5.4), then the Assets card as text behind a disclosure in its own heading
// (H11a.3), its first row the Engine (H11b.1), and the cards of the settings
// (fe/briefs/02e-model-profile-cards.md, section 1). The page is hardware-free
// (brief 22, IP5.5): each card keeps only the fields of
// checks::MODEL_PROFILE_STAY_KEYS, and the four cards of the placement and the
// memory are the instance profile entry's (brief 26). The Embeddings card's two
// controls, the KV cache card's control, the Chat / reasoning and Sampling
// overrides cards' fields, the Vision card's controls and the Speculative
// decoding card's controls are editable, and
// the save bar at the end of the settings writes what changed
// (fe/briefs/02h-model-profile-save.md, sub-slices 2h.1, 2h.4, 2h.5, 2h.7 and 2h.8,
// criteria 130 to 149, 155 to 157, 164, 175 to 182 and 183 to 188, read by key in
// save.ts as the Server page reads its own); every other control stays
// disabled, and its settings are changed in pai-config. The jump list under the
// h2 names the cards and moves the focus to one of them, its list opened below
// 1280 px by a disclosure (fe/briefs/08-hearth-h10-h11.md, H10), the jump to
// Assets opening that card (H11a.6), and a save refusal
// naming a field that takes no focus says what it is and which card it sits on
// (fe/briefs/02h-model-profile-save.md, sub-slice 2h.10, criteria 194 to 198a).
// A model profile no instance profile lists is deleted from its own page, the
// delete asked in a confirm in place (fe/briefs/22-model-sources.md, slice 22D,
// criteria 22 D.1 to 22 D.7), the way 16 17b has it on a server profile; the
// bar's Delete is switched off while an instance profile lists the model
// (brief 22, IP5.6).
import ArchUnknownText from './ArchUnknownText.tsx'
import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  readModelInfo,
  sessionRevoked,
} from './api.ts'
import { tickBox, type Boxed } from './boxed.ts'
import { CardControls, useCardMemory } from './CardControls.tsx'
import Card, { ChangedCount } from './Card.tsx'
import {
  DeleteFilesBlock,
  removedFiles,
  showsFileList,
  useDeleteFiles,
  type DeletedFiles,
} from './DeleteFiles.tsx'
import {
  ChangedText,
  FieldError,
  FieldsOff,
  fieldClass,
  useFieldsOff,
  type ElsewhereProp,
} from './Field.tsx'
import type { InstancesStore, TagsRefusal } from './Instances.tsx'
import { TagsField, type TagsWrite } from './TagsField.tsx'
import StrataModelForm, {
  strataRows,
  STRATA_REFUSALS,
  useStrataForm,
} from './StrataModelForm.tsx'
import {
  fileBaseName,
  fileSize,
  hfRepoHref,
  ModelSourceFields,
  useModelSource,
  type ModelSource,
} from './ModelSource.tsx'
import { FileBrowse, type BrowseSource } from './BrowseFiles.tsx'
import {
  OptionalPickerView,
  radioId,
  useOptionalPicker,
  type DraftSide,
  type OptionalPicker,
  type ProjectorSide,
} from './OptionalPicker.tsx'
import { DiscardDialog } from './Dialog.tsx'
import {
  applied,
  fieldControl,
  fieldTakesFocus,
  cardIdOfKey,
  focusControl,
  focusFailure,
  focusField,
  type CheckedRow,
} from './formFocus.ts'
import { Icon } from './Icon.tsx'
import {
  LLAMA,
  STRATA,
  engineName,
  engineWords,
  useEngines,
  type EngineEntry,
} from './engines.ts'
import DownloadPanel from './DownloadPanel.tsx'
import StrataPrepare, {
  offerPrepared,
  signalPrepared,
} from './StrataPrepare.tsx'
import { statusWithNames, useReadAgainFocus } from './NamesFailed.tsx'
import { useNames, writeModelName } from './names.ts'
import { profileNameFailure, sameFileValues, useNameEdit } from './NameEdit.tsx'
import { ReadAgain } from './ReadAgain.tsx'
import PageHeading from './PageHeading.tsx'
import ModelProfileCards, {
  SHARED_KEYS,
  cardHeadingId,
  cardJumps,
  checkRows,
  checkboxDirty,
  checkboxError,
  checkboxSend,
  checkboxState,
  NGRAM_TYPES,
  ngramBoxKeyOf,
  deviceSend,
  deviceState,
  fieldId,
  fieldPlace,
  numberError,
  boxedSend,
  numberStates,
  pageCards,
  SHARED_CARD,
  pageCheckboxRows,
  pageDeviceRows,
  pageEditableRows,
  pageBoxedRows,
  pageTextRows,
  rowsOf,
  ruleLocked,
  selectSend,
  selectState,
  specTypeEntries,
  textError,
  textSend,
} from './ModelProfileCards.tsx'
import { factsRead } from './GpuSplit.tsx'
import {
  modelProfileInUse,
  modelProfileInUseReason,
} from './modelProfileDelete.ts'
import { useFieldErrors, type RefusalTable } from './refusal.ts'
import {
  deleteRow,
  ProfileList,
  RowConfirm,
  type AlertWords,
} from './RowDelete.tsx'
import { Chip, ChipList } from './Chip.tsx'
import { HintBox, HintTip, useHint } from './Hint.tsx'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { NotConvergedBar } from './NotConverged.tsx'
import { reasonWords, type NotConvergedRow } from './unfit.ts'
import { sendFailure, saveAnswer, type SaveAnswer } from './save.ts'
import {
  applyEdits,
  clashLabels,
  clashesOf,
  stillEdited,
  type Edits,
} from './rebase.ts'
import {
  SaveBar,
  useAsk,
  useDirtyReport,
  useSaveAlert,
  useSaveBarPadding,
  useWarnOnLeave,
} from './SaveBar.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileIdUnreadable,
} from './route.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import type { Session, SignedOut } from './session.ts'
import { CardBox, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'

/** One model profile as the document read gives it (brief 121, NB7): the
 * record's shared keys, and a form for each engine the profile is on, null for
 * the one it is not. `values` holds the shared keys and the llama.cpp form's
 * keys in ONE record: the shared keys belong to no form, so the two never name
 * the same key, and the page's draft, its rows and its rebase read both alike.
 * The Strata form's keys are its own. */
type ModelProfileDoc = {
  id: string
  /** The instance profiles that list this model, in the order the read listed
   *  them (brief 22, IP5.0): who uses the profile, and the reason its Delete
   *  cannot act. A read that names none, a file of an earlier release, is a
   *  profile nobody lists (IP5.6, the list's rule too). */
  usedBy?: string[]
  /** The profile's name (28 V2b.1): null when it could not be read. */
  name?: string | null
  /** The Shadows of this model (brief 88.22): one per instance profile entry
   *  that serves it, in the read's order. Absent on an older bff's read. */
  shadows?: ShadowOf[]
  /** The profile's tags (31 MT2): a list of strings, or absent. */
  tags?: unknown
  values: Record<string, string>
  revision: string
  /** The llama.cpp form, null when the profile has none. `origin` is where the
   *  profile was downloaded from (brief 48, CM7d), read loosely: `originOf`
   *  treats a malformed shape as absent (48.35). */
  llama: { available: boolean; projectUrl: string; origin: unknown } | null
  /** The Strata form, null when the profile has none. */
  strata: { available: boolean; values: Record<string, string> } | null
}

/** One Shadow of the model, as the read lists it (brief 88.22). */
type ShadowOf = {
  profile: string
  profileName: string
  id: string
  name: string
  /** The configuration's switch (brief 96): only `false` disables it. */
  enabled?: boolean
  /** The engine whose form the configuration serves. */
  engine?: string
}

/** What the read gave: the model profile, the key of its message, signed out. */
type Answer =
  | { doc: ModelProfileDoc }
  | {
      error:
        'client-not-authorized' | 'client-unavailable' | 'not-found' | 'failed'
    }
  | 'signed-out'
  | 'revoked'

/** Brief 101 (101.2): the `ple` the page holds is the file's list trimmed of spaces and tabs, at
 * arrival, so the field, the changed mark and the save compare the same text. */
function trimmedPle(doc: ModelProfileDoc): ModelProfileDoc {
  const ple = doc.values['ple']
  return ple === undefined
    ? doc
    : { ...doc, values: { ...doc.values, ple: ple.trim() } }
}

function isStrings(value: unknown): value is Record<string, string> {
  return (
    isRecord(value) && Object.values(value).every((v) => typeof v === 'string')
  )
}

/** The document the read answered, in the page's shape; null for a body that
 * is none (a form is null or an object with its `available` and `values`). */
function documentOf(body: unknown): ModelProfileDoc | null {
  if (
    !isRecord(body) ||
    typeof body.id !== 'string' ||
    typeof body.revision !== 'string' ||
    !isStrings(body.values) ||
    !isRecord(body.forms) ||
    (body.usedBy !== undefined && !Array.isArray(body.usedBy)) ||
    (body.shadows !== undefined && !Array.isArray(body.shadows))
  )
    return null
  const llama = body.forms['llama.cpp']
  const strata = body.forms.strata
  const llamaOk =
    llama === null ||
    (isRecord(llama) &&
      typeof llama.available === 'boolean' &&
      typeof llama.projectUrl === 'string' &&
      isStrings(llama.values))
  const strataOk =
    strata === null ||
    (isRecord(strata) &&
      typeof strata.available === 'boolean' &&
      isStrings(strata.values))
  if (!llamaOk || !strataOk) return null
  return {
    id: body.id,
    usedBy: body.usedBy as string[] | undefined,
    name: body.name as string | null | undefined,
    shadows: body.shadows as ShadowOf[] | undefined,
    tags: body.tags,
    values: {
      ...body.values,
      ...(isRecord(llama) ? (llama.values as Record<string, string>) : {}),
    },
    revision: body.revision,
    llama: isRecord(llama)
      ? {
          available: llama.available as boolean,
          projectUrl: llama.projectUrl as string,
          origin: llama.origin,
        }
      : null,
    strata: isRecord(strata)
      ? {
          available: strata.available as boolean,
          values: strata.values as Record<string, string>,
        }
      : null,
  }
}

/** The read's `origin` (brief 48, CM7d): the repo, the tag and the commit the
 *  profile was downloaded from. A profile made from a local file has none, and
 *  an origin that is not an object, or whose repo or commit is not a string,
 *  is treated as absent and fails no read (48.35); a tag that is not a string
 *  reads as the empty one. */
type ModelOrigin = { repo: string; tag: string; commit: string }

function originOf(value: unknown): ModelOrigin | null {
  if (
    !isRecord(value) ||
    typeof value.repo !== 'string' ||
    typeof value.commit !== 'string'
  )
    return null
  return {
    repo: value.repo,
    tag: typeof value.tag === 'string' ? value.tag : '',
    commit: value.commit,
  }
}

/** The Drafter: the first entry that is not an n-gram one. */
function specTypeDrafter(specType: string): string {
  return (
    specTypeEntries(specType).find((entry) => !entry.startsWith('ngram-')) ?? ''
  )
}

/** The N-gram drafters: the `ngram-` entries, in the value's order. */
function specTypeNgrams(specType: string): string {
  return specTypeEntries(specType)
    .filter((entry) => entry.startsWith('ngram-'))
    .join(', ')
}

/** The label the option carries: the engine, marked when it is not installed. */
function engineOption(available: boolean): string {
  return available
    ? engineName(LLAMA)
    : t('model-profiles-engine-not-available', engineName(LLAMA))
}

/** Not a strings key: an acronym, as the GUI labels it. */
const MMPROJ = 'MMProj'

/** One Assets row. `path` is false for the engine id, which is not a path and
 * so sits in the body font, with no mono (H11b.1). */
type AssetRow = { label: string; value: string; path: boolean }

/** A row whose value is a path, the class of 2d.74. */
function pathRow(label: string, value: string): AssetRow {
  return { label, value, path: true }
}

/** The value's class: a path is mono, an empty value is the muted "(none)",
 * and a value that is neither carries none. */
function assetClass(row: AssetRow): string | undefined {
  return row.path ? (row.value === '' ? 'muted' : 'mono') : undefined
}

/** One Assets row as a term and its value. */
function AssetItem(row: AssetRow) {
  return (
    <Fragment key={row.label}>
      <dt>{row.label}</dt>
      <dd className={assetClass(row)}>
        {row.value === '' ? t('model-profile-value-none') : row.value}
      </dd>
    </Fragment>
  )
}

/** The Assets card's pairs, in the GUI's order, values as the file holds them.
 * The Engine row leads (H11b.1: the Engine field of 70 became this row). */
function assetRows(doc: ModelProfileDoc): AssetRow[] {
  const values = doc.values
  const specType = values['spec-type'] ?? ''
  return [
    {
      label: t('model-profile-engine'),
      value: engineOption(doc.llama?.available ?? true),
      path: false,
    },
    pathRow(t('model-profile-project-url'), doc.llama?.projectUrl ?? ''),
    pathRow(t('model-profile-drafter'), specTypeDrafter(specType)),
    pathRow(t('model-profile-ngram-drafters'), specTypeNgrams(specType)),
  ]
}

/** Brief 103 (103.1 to 103.9): `ple`, a growing textarea of the Assets card with a Browse
 * button beside it. Enter writes nothing, pasted line breaks are removed; Browse's Choose
 * appends the picked path to the list. Its label, hint, changed mark and a refusal's text
 * stay as brief 101 has them. */
function PleField({
  off,
  value,
  changed,
  error,
  read,
  onEdit,
}: {
  /** The save runs: the field is off until it answers (101.6). */
  off: boolean
  value: string
  changed: boolean
  error: string | undefined
  /** The page's folder read, the one the model field reads (103.7). */
  read: Pick<
    ModelSource,
    'ids' | 'folder' | 'setFolder' | 'canRetry' | 'readFolder'
  >
  onEdit: (text: string) => void
}) {
  const disabled = useFieldsOff(off)
  const id = fieldId('ple')
  const [status, setStatus] = useState('')
  const described = [
    `${id}-hint`,
    error === undefined ? undefined : `${id}-error`,
    changed ? `${id}-changed` : undefined,
  ]
    .filter((one) => one !== undefined)
    .join(' ')
  /** Choose (103.8): the path after the held list and a comma, or alone on a blank field;
   * a path the list already holds is not added again. */
  function append(path: string) {
    const held = value.trim()
    const name = fileBaseName(path)
    if (held.split(',').some((part) => part.trim() === path)) {
      setStatus(t('model-profile-ple-listed', name))
      return
    }
    setStatus(t('file-picked', name))
    onEdit(held === '' ? path : `${held},${path}`)
  }
  const browse: BrowseSource = {
    ...read,
    picked: '',
    choose: (row) => append(row.path),
  }
  return (
    <div className={fieldClass(changed)}>
      <div className="field-label">
        <label htmlFor={`${id}-control`}>{t('model-profile-ple')}</label>
      </div>
      <div className="field-control">
        <textarea
          id={`${id}-control`}
          rows={2}
          className="mono"
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
          autoComplete="off"
          value={value}
          disabled={disabled}
          aria-invalid={error === undefined ? undefined : true}
          aria-describedby={described}
          onKeyDown={(e) => {
            // An input method's composition keeps its Enter (SaveBar's rule).
            if (e.key === 'Enter' && !e.nativeEvent.isComposing)
              e.preventDefault()
          }}
          onChange={(e) => onEdit(e.target.value.replace(/[\r\n]+/g, ''))}
        />
        <FileBrowse
          ctl={browse}
          kind="table"
          label={t('model-profile-ple-file')}
          disabled={disabled}
        />
      </div>
      <div>
        <p className="muted" id={`${id}-hint`}>
          {t('model-profile-ple-hint')}
        </p>
        <p role="status" className="save-status" aria-live="polite">
          {status}
        </p>
      </div>
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
      {changed && <ChangedText id={id} />}
    </div>
  )
}

/** The tags a document carries (31 A.4): a list of strings, else none. */
function tagsOf(value: unknown): string[] {
  return Array.isArray(value) && value.every((one) => typeof one === 'string')
    ? value
    : []
}

/** Writes a model profile's whole tag list (`PUT /api/profiles/model/<id>/tags`,
 * 31 MT2): 'saved' on 2xx, 'signed-out' on 401, 'revoked' on a 403
 * `session-not-administrator`, a refusal as its key and args, else 'failed'. */
async function writeModelTags(id: string, tags: string[]): Promise<TagsWrite> {
  try {
    const reply = await call(
      `/api/profiles/model/${encodeURIComponent(id)}/tags`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ tags }),
      },
    )
    if (reply.ok) return 'saved'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const refusal = apiError(reply.body)
    return refusal === null ? 'failed' : { ...refusal, status: reply.status }
  } catch {
    return 'failed'
  }
}

/** The text of a refusal the tags route answered (31 A.7, A.8): the 422 of the
 * rule is the box's error, a 404 says the profile is gone, a 504 reached the
 * manager, and a key nobody knows is shown with its key. */
function modelTagRefusalText(refusal: TagsRefusal): string {
  const { key, args, status } = refusal
  switch (key) {
    case 'server-bad-tags':
      return t('api-server-bad-tags', ...args)
    case 'no-model-profile-named':
      return t('model-profile-gone')
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-unavailable':
      return t('api-client-unavailable')
    case 'client-timeout':
      return t('write-timeout')
    default:
      return status === 422 ? t('api-other', key) : t('request-failed')
  }
}

async function readModelProfile(id: string): Promise<Answer> {
  try {
    const reply = await call(
      `/api/profiles/model/${encodeURIComponent(id)}/document`,
    )
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      const key = apiError(reply.body)?.key
      switch (key) {
        case 'client-not-authorized':
        case 'client-unavailable':
          return { error: key }
        case 'no-model-profile-named':
          return { error: 'not-found' }
        default:
          return { error: 'failed' }
      }
    }
    const doc = documentOf(reply.body)
    return doc === null ? { error: 'failed' } : { doc: trimmedPle(doc) }
  } catch {
    return { error: 'failed' }
  }
}

export default function ModelProfilePage({
  id,
  store,
  onSignedOut,
  onRenewed,
  onDirty,
  nameOf,
  onInstances,
}: {
  /** The id from the address, while the read has not answered. */
  id: string
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the bar's dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
  /** The instance list's store: the tags pill reads it when it opens (31 B.4). */
  store: InstancesStore
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // Raised by the bar's Reload (145): `reads` starts the read again, `asked`
  // holds the model profile the read was asked for.
  const [reads, setReads] = useState(0)
  // A save asks for the model file's facts again (116, review D1).
  const [factReads, setFactReads] = useState(0)
  // The newest read of the file: a name read that lands after it is dropped (28 V2b.2, round 4 F5).
  const newest = useRef(0)
  const asked = useRef<string | null>(null)
  // The sign-ins in the bar's dialog (152): `rereads` remounts the form and
  // reads the model profile again for the new session, `dropped` says the edits
  // went with it, `kept` counts the sign-ins that kept the page (ends the alert).
  const [signIns, setSignIns] = useState({
    rereads: 0,
    dropped: false,
    kept: 0,
  })
  // Whether the form on screen has edits to lose (152).
  const dirty = useRef(false)
  // Brief 22, slice 22D: the model profile this page deleted (22 D.3), and the
  // read again of a delete that found it gone, which lands on the paragraph
  // saying there is no such model profile (22 D.6, 17b review D2).
  const [deleted, setDeleted] = useState(false)
  // CM7c (brief 48): what the delete removed with the profile, for the
  // paragraph that says so (48.30).
  const [deletedFiles, setDeletedFiles] = useState<DeletedFiles | null>(null)
  const [focusMissing, setFocusMissing] = useState(false)
  // The rename's reads (28 V2d.6): `renames` counts them, `renamedDoc` is the
  // latest, and the form adopts its revision only when its values are the loaded ones.
  const [renames, setRenames] = useState(0)
  const [renamedDoc, setRenamedDoc] = useState<ModelProfileDoc | null>(null)
  // The sign-in of a rename's 401 or of its restart offer (28 V2d.5, 17d review D1).
  const [renameAsking, setRenameAsking] = useState(false)
  const renameOffer = useRef('model-profile-name')
  // Brief 100 (100.2): the MTP head count of the model file, read once per
  // arrival beside the profile; kept with the id it answers for.
  const [heads, setHeads] = useState<{
    id: string
    n: number
    arch: string | null
    known: boolean | null
  } | null>(null)
  const offerMtp = heads !== null && heads.id === id && heads.n > 0
  // The architecture the installed llama.cpp does not know (brief 116, CL116.2).
  const archUnknown =
    heads !== null && heads.id === id && heads.known === false
      ? heads.arch
      : null

  useEffect(() => {
    // `.` and `..` are sent to no read at all (59a): the page says there is no
    // such model profile, as a 404 would.
    if (modelProfileIdUnreadable(id)) return
    // The read a Reload asked for is the one asked for THIS model profile: the
    // mark is spent here, so it cannot outlive the model profile that asked
    // for it (145).
    const reload = asked.current === id
    asked.current = null
    let live = true
    readModelProfile(id).then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked') {
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
        return
      }
      // A read a Reload asked for answers the page like a first visit: the
      // message its key gives (145).
      setAnswer(a)
      if (reload) document.getElementById('page-heading')?.focus()
    })
    return () => {
      live = false
    }
  }, [id, onSignedOut, reads])

  // The model file's facts follow the page's reads and every save (brief 116,
  // review D1): an answer with no facts takes the architecture away and keeps
  // the MTP count as it was.
  useEffect(() => {
    if (modelProfileIdUnreadable(id)) return
    let live = true
    readModelInfo(id).then((info) => {
      if (!live) return
      if (info !== null && 'facts' in info)
        setHeads({
          id,
          n: info.facts.mtpHeads,
          arch: info.facts.architecture,
          known: info.facts.architectureKnown,
        })
      else
        setHeads((h) =>
          h !== null && h.id === id ? { ...h, arch: null, known: null } : h,
        )
    })
    return () => {
      live = false
    }
  }, [id, reads, factReads])

  // The paragraph of a delete that went through takes the focus (22 D.3).
  useEffect(() => {
    if (deleted) document.getElementById('model-profile-deleted')?.focus()
  }, [deleted])

  // The paragraph the delete's read again lands on takes the focus, so the
  // focus does not end on the body once the form and its confirm are gone
  // (22 D.6, 17b review D2).
  useEffect(() => {
    if (focusMissing)
      document.getElementById('model-profile-not-found')?.focus()
  }, [focusMissing, answer])

  const trackDirty = useCallback(
    (d: boolean) => {
      dirty.current = d
      onDirty(d)
    },
    [onDirty],
  )

  /** Reads the model profile again, the edits discarded: the settings give place to
   * the page's loading status until the read lands (145). */
  function reload() {
    newest.current += 1
    asked.current = id
    setAnswer(undefined)
    setReads((n) => n + 1)
  }

  /** The name read again beside the form (28 V2b.2, round 3): the form keeps its
   *  edits, so only the name of the answer changes. true when the read answered. */
  async function readName(adopt = false, sent?: string): Promise<boolean> {
    const mine = newest.current
    const a = await readModelProfile(id)
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return false
    }
    // A rename's read (28 V2d.5, 28 V2d.6, N1, N3): a document is adopted, its
    // name and its revision for the form's rule; a gone profile shows its page
    // with the focus on the h1; any other failure keeps the form and shows the
    // name the write sent.
    if (adopt && mine === newest.current) {
      if (typeof a === 'object' && 'doc' in a) {
        const fresh = a.doc
        flushSync(() => {
          setAnswer((now) =>
            typeof now === 'object' && now !== null && 'doc' in now
              ? { ...now, doc: { ...now.doc, name: fresh.name } }
              : now,
          )
          setRenamedDoc(fresh)
          setRenames((n) => n + 1)
        })
        return true
      }
      if (typeof a === 'object' && 'error' in a && a.error === 'not-found') {
        flushSync(() => setAnswer(a))
        document.getElementById('page-heading')?.focus()
        return false
      }
    }
    if (typeof a !== 'object' || !('doc' in a)) {
      if (adopt && sent !== undefined && mine === newest.current) showName(sent)
      return false
    }
    // A newer read of the file has answered the name since: its name stands.
    if (mine !== newest.current) return true
    showName(a.doc.name)
    return true
  }

  /** The name the answer shows: its document keeps its values and its form. */
  function showName(name: ModelProfileDoc['name']) {
    flushSync(() =>
      setAnswer((now) =>
        typeof now === 'object' && now !== null && 'doc' in now
          ? { ...now, doc: { ...now.doc, name } }
          : now,
      ),
    )
  }

  /** Reads the model profile again beside what is on screen, the form and the
   * delete's confirm staying as they are: the read answers the refusal the
   * delete got (22 D.4, 22 D.6, 22 D.7, as 16 17b.9). */
  function reread() {
    newest.current += 1
    setReads((n) => n + 1)
  }

  /** A sign-in in the bar's dialog (152): the form stays for the same user;
   * for another one its edits are dropped and the model profile is read again, and
   * the app gives the focus to the h1. */
  function renewed(session: Session) {
    const dropped = dirty.current
    const kept = onRenewed(session)
    setSignIns((s) =>
      kept
        ? { ...s, kept: s.kept + 1 }
        : { ...s, rereads: s.rereads + 1, dropped: s.dropped || dropped },
    )
    if (!kept) {
      setAnswer(undefined)
      setReads((n) => n + 1)
    }
    return kept
  }

  const names = useNames()
  // The engines are read when this page mounts, so the prepare is offered as soon
  // as the profile is (99.2).
  const engines = useEngines()
  // The heading is the model profile's own name (28 V2b.1): the kind's heading
  // while the read has not answered, and null (the names-failed line) when the
  // file could not be named.
  const docName =
    answer !== undefined && typeof answer === 'object' && 'doc' in answer
      ? answer.doc.name
      : undefined
  const shown =
    typeof docName === 'string' ? docName : t('model-profile-heading')
  const nameUnread = docName === null
  // A reference the names read does not give (28 V2a.4): the instance profiles
  // that list the model.
  const namesUnread =
    nameUnread ||
    (names.names !== null &&
      answer !== undefined &&
      typeof answer === 'object' &&
      'doc' in answer &&
      (answer.doc.usedBy ?? []).some(
        (one) => names.nameOf('instance', one) === null,
      ))
  const again = useReadAgainFocus(nameUnread, namesUnread)
  // The pencil after the heading (28 V2d.1): the name the page shows, and none
  // while the name is not read or the page is not found.
  const edit = useNameEdit({
    fieldId: 'model-profile-name',
    current: typeof docName === 'string' ? docName : undefined,
    words: {
      edit: t('profile-name-edit'),
      label: t('profile-name-label'),
      hint: t('model-profile-name-edit-hint'),
      save: t('profile-name-save'),
      cancel: t('profile-name-cancel'),
      saving: t('profile-name-saving'),
    },
    empty: t('field-error-required'),
    // A rename changes the template's label only: no served name moves, so
    // no instance needs a restart (brief 91, 91.9).
    outcomeOf: (trimmed, sent) =>
      sent ? t('profile-name-saved', trimmed) : '',
    write: async (trimmed) => {
      const answer = await writeModelName(id, trimmed)
      return typeof answer === 'object' && 'running' in answer
        ? 'saved'
        : answer
    },
    failure: (result) => profileNameFailure('model', result),
    renewals: signIns.kept,
    onSignIn: () => {
      renameOffer.current = 'model-profile-name'
      setRenameAsking(true)
    },
    onSaved: (sent) => {
      void readName(true, sent)
      void names.read()
    },
  })
  /** A sign-in of a rename's 401 or of the restart offer (28 V2d.5): the page
   *  keeps what it holds, and the focus goes back to the control that asked. */
  function renameSignedIn(session: Session) {
    const kept = renewed(session)
    flushSync(() => setRenameAsking(false))
    if (kept) document.getElementById(renameOffer.current)?.focus()
  }
  function closeRenameAsking() {
    flushSync(() => setRenameAsking(false))
    document.getElementById(renameOffer.current)?.focus()
  }
  if (deleted) {
    // The model profile is gone: the page is the one paragraph that says so,
    // focused, and the link back to the list (22 D.3, as 16 17b.8). The form
    // went with it, so the page asks nothing about unsaved changes any more.
    // The Strata kept line's sentence, split where its names go (99b.9).
    const [strataKeptLead = '', strataKeptTail = ''] = t(
      'model-profile-strata-kept',
      '\u0001',
    ).split('\u0001')
    return (
      <>
        <PageHeading text={shown} />
        <p id="model-profile-deleted" tabIndex={-1}>
          {deletedFiles !== null && deletedFiles.count > 0
            ? t(
                'model-profile-deleted-with-files',
                shown,
                String(deletedFiles.count),
                fileSize(deletedFiles.bytes),
              )
            : t('model-profile-deleted', shown)}
        </p>
        {deletedFiles !== null && deletedFiles.strataKept.length > 0 && (
          <p>
            {strataKeptLead}
            {deletedFiles.strataKept.map((file, n) => (
              <Fragment key={file}>
                {n > 0 && ', '}
                <span className="mono">{file}</span>
              </Fragment>
            ))}
            {strataKeptTail}
          </p>
        )}
        {deletedFiles !== null && deletedFiles.failed.length > 0 && (
          <p role="alert">
            {t('delete-files-failed', deletedFiles.failed.join(', '))}
          </p>
        )}
        <p>
          <a href="#/profiles/model">{t('model-profile-back')}</a>
        </p>
      </>
    )
  }
  return (
    <>
      <p className="model-profile-back">
        <a href="#/profiles/model">
          <Icon name="chevron-left" />
          {t('model-profile-back')}
        </a>
      </p>
      <PageHeading text={shown} actions={edit.pencil} />
      {edit.block}
      {/* The names-failed line is always in the page, so its words land in a
          node that was already there (28 V2b.2). */}
      <p role="status" id="model-profile-names-status">
        {statusWithNames('', namesUnread, names.reading)}
      </p>
      {namesUnread && (
        <button
          type="button"
          className="secondary names-again"
          onClick={() =>
            again(() =>
              Promise.all([
                nameUnread ? readName() : Promise.resolve(true),
                names.read(),
              ]),
            )
          }
        >
          {t('read-again')}
        </button>
      )}
      <Body
        key={signIns.rereads}
        id={id}
        offerMtp={offerMtp}
        archUnknown={archUnknown}
        answer={answer}
        twoEngines={engines.ids.length >= 2}
        store={store}
        dropped={signIns.dropped}
        renewals={signIns.kept}
        onDirty={trackDirty}
        onReload={reload}
        onRenewed={renewed}
        onDeleted={(removed) => {
          setDeletedFiles(removed)
          setDeleted(true)
        }}
        onMissing={() => setFocusMissing(true)}
        onReread={reread}
        onSavedFile={() => setFactReads((n) => n + 1)}
        nameOf={nameOf}
        onInstances={onInstances}
        renames={renames}
        renamedDoc={renamedDoc}
      />
      {renameAsking && (
        <SignInDialog onSignedIn={renameSignedIn} onClose={closeRenameAsking} />
      )}
    </>
  )
}

/** The page's content: the loaded model profile, or the message. */
function Body({
  id,
  offerMtp,
  archUnknown,
  answer,
  twoEngines,
  store,
  dropped,
  renewals,
  renames,
  renamedDoc,
  onDirty,
  onReload,
  onRenewed,
  onDeleted,
  onMissing,
  onReread,
  onSavedFile,
  nameOf,
  onInstances,
}: {
  id: string
  /** The model file embeds MTP heads, so the draft picker offers them (100.3). */
  offerMtp: boolean
  /** The model file's architecture when llama.cpp does not know it (116). */
  archUnknown: string | null
  answer: Answer | undefined
  /** The node runs two engines (98.11): the page offers the prepare for Strata. */
  twoEngines: boolean
  /** The instance list's store: the tags pill reads it when it opens (31 B.4). */
  store: InstancesStore
  /** The edits were dropped by a sign-in as another session (152). */
  dropped: boolean
  /** The rename reads the form has seen, and the latest one (28 V2d.6). */
  renames: number
  renamedDoc: ModelProfileDoc | null
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  onDirty: (dirty: boolean) => void
  onReload: () => void
  onRenewed: (session: Session) => boolean
  /** The delete went through (22 D.3): the page becomes the paragraph saying so. */
  onDeleted: (removed: DeletedFiles | null) => void
  /** The delete found the model profile gone (22 D.6): the read again lands on
   * its paragraph, which takes the focus. */
  onMissing: () => void
  /** The model profile is read again beside the form (22 D.4, 22 D.6, 22 D.7). */
  onReread: () => void
  /** A save went through: the model file's facts are read again (116). */
  onSavedFile: () => void
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
}) {
  if (modelProfileIdUnreadable(id)) {
    return <p>{t('model-profile-gone')}</p>
  }
  if (answer === undefined) {
    // The cards' skeleton (17a.4): two cards, the shape of the page's form.
    return (
      <Loading
        text={t('model-profile-loading')}
        shape={
          <>
            <CardBox />
            <CardBox />
          </>
        }
      />
    )
  }
  if (answer === 'signed-out' || answer === 'revoked') {
    return <LoadingText text={t('model-profile-loading')} />
  }
  if ('doc' in answer)
    return (
      <Content
        doc={answer.doc}
        offerMtp={offerMtp}
        archUnknown={archUnknown}
        twoEngines={twoEngines}
        store={store}
        dropped={dropped}
        renewals={renewals}
        renames={renames}
        renamedDoc={renamedDoc}
        onDirty={onDirty}
        onReload={onReload}
        onRenewed={onRenewed}
        onDeleted={onDeleted}
        onMissing={onMissing}
        onReread={onReread}
        onSavedFile={onSavedFile}
        nameOf={nameOf}
        onInstances={onInstances}
      />
    )
  if (answer.error === 'client-not-authorized') {
    return <p>{t('api-client-not-authorized')}</p>
  }
  if (answer.error === 'client-unavailable') {
    return (
      <>
        <p>{t('api-client-unavailable')}</p>
        <ReadAgain onRead={async () => onReload()} />
      </>
    )
  }
  if (answer.error === 'not-found') {
    // The paragraph is a place the focus can take: the read again after a
    // delete lands here, and the form and its confirm are gone with the
    // profile (22 D.6, 17b review D2).
    return (
      <p id="model-profile-not-found" tabIndex={-1}>
        {t('model-profile-gone')}
      </p>
    )
  }
  return (
    <>
      <p>{t('model-profile-load-failed')}</p>
      <ReadAgain onRead={async () => onReload()} />
    </>
  )
}

/** What a save answered: the values and the revision the form is dirty
 * against now, and what the bar says about it. */
type Loaded = { revision: string; values: Record<string, string> }

/** The keys of the three pickers (40 F.13): the repo field's, the projector's and the draft's. */
const HF_KEYS = ['hf-repo', 'hf-file']
const MM_KEYS = ['mmproj-url', 'mmproj', 'no-mmproj']
const DRAFT_KEYS = ['model-draft', 'hf-repo-draft', 'spec-type']

/** The keys a save nulls to drop a download the document holds (brief 49,
 *  49.8): the four download keys, and the draft file that leaves with
 *  `hf-repo-draft`. Their nulls are no edit of their own (49.6, 49.7: the
 *  held key alone marks nothing changed); an edit of one of them is a
 *  picker's, and a dirty picker counts on its own. */
const DROPPED_KEYS = new Set([
  'hf-repo',
  'hf-file',
  'mmproj-url',
  'hf-repo-draft',
  'model-draft',
])

/** The clash map without the keys given (40 F.14: a Use takes them back). */
function withoutKeys(
  clash: Record<string, string | null>,
  keys: string[],
): Record<string, string | null> {
  const next = { ...clash }
  for (const key of keys) delete next[key]
  return next
}

/** The refusals of a model profile save (28 V2b.5): the instance id of the
 * three render refusals is said by the instance's name. The Strata form's keys
 * (and the shared rows' Strata range) follow the llama.cpp ones (brief 121). */
function refusalsFor(instance: (id: string) => string): RefusalTable {
  const llama = llamaRefusals(instance)
  return {
    text: (key, args, field) =>
      llama.text(key, args, field) ?? STRATA_REFUSALS.text(key, args, field),
    field: (key, args) =>
      llama.field(key, args) ?? STRATA_REFUSALS.field(key, args),
  }
}

function llamaRefusals(instance: (id: string) => string): RefusalTable {
  return {
    text: (key, args, field) => {
      switch (key) {
        case 'not-whole-number-in-range':
          return t('api-not-whole-number-in-range', ...args)
        case 'comment-markers':
          return t('api-comment-markers', ...args)
        case 'not-a-number':
          return t('api-not-a-number', ...args)
        case 'not-one-of':
          return t('api-not-one-of', ...args)
        case 'not-json-object':
          return t('api-not-json-object', ...args)
        case 'min-above-max':
          return t('api-min-above-max', ...args)
        case 'fit-target-format':
          return t('api-fit-target-format', ...args)
        case 'moe-cache-with-tensor-split':
          return t('api-moe-cache-with-tensor-split', ...args)
        case 'load-on-startup-over-max':
          return t('api-load-on-startup-over-max', ...args)
        case 'load-on-startup-unlimited':
          return t('api-load-on-startup-unlimited', ...args)
        case 'model-profile-no-model':
          return t('api-model-profile-no-model', ...args)
        // 22 E.6: the sources the picker names.
        case 'model-profile-model-not-listed':
          return t('api-model-profile-model-not-listed', ...args)
        case 'model-profile-bad-source':
          return field === 'model-draft'
            ? t('api-model-profile-bad-draft-source', ...args)
            : t('api-model-profile-bad-source', ...args)
        // Brief 49 (49.11): the six repo refusals of 40 F.6 and F.12 are gone
        // with the page's repo choices; an answer with their key is no longer
        // one this page can cause and shows api-other. Brief 40 (40 F.6): the
        // projector's switch refusal stays.
        case 'model-profile-projector-off':
          return t('api-model-profile-projector-off', ...args)
        case 'hf-repo-invalid':
          return t('api-hf-repo-invalid', ...args)
        case 'override-no-pattern':
          return t('api-override-no-pattern', ...args)
        case 'override-no-device':
          return t('api-override-no-device', ...args)
        // Brief 21 TP2, 21 T.12: the two checks of `override-tensor` the manager
        // answers beside the pattern and device ones.
        case 'override-tensor-space':
          return t('api-override-tensor-space', ...args)
        case 'override-bad-device':
          return t('api-override-bad-device', ...args)
        case 'invalid-model-profile-id':
          return t('api-invalid-model-profile-id', ...args)
        case 'model-profile-name-taken':
          return t('api-model-profile-name-taken', ...args)
        case 'model-profile-over-memory':
          return t(
            'api-model-profile-over-memory',
            args[0] ?? '',
            instance(args[1] ?? ''),
            ...args.slice(2),
          )
        case 'model-profile-model-missing':
          return t(
            'api-model-profile-model-missing',
            args[0] ?? '',
            instance(args[1] ?? ''),
            ...args.slice(2),
          )
        case 'device-bad-name':
          return t('api-device-bad-name', ...args)
        // Brief 19, 19 G.18: the device the profile names is outside the
        // instance's server profile. The args are [profile, instance, key,
        // device].
        case 'model-profile-device-outside':
          return t(
            'api-model-profile-device-outside',
            args[0] ?? '',
            instance(args[1] ?? ''),
            ...args.slice(2),
          )
        // Brief 44 (DW6b): a save that asks for a download the instance cannot
        // write: the model profile, the instance by name, the folder, the account.
        case 'models-dir-not-writable':
          return reasonWords({ key, args }, instance)
        case 'tensor-split-format':
          return t('api-tensor-split-format', ...args)
        // Brief 22, IP5.7: the setting is the instance profile entry's, so the
        // bff refuses it by name. The name is the 422's `field`, which
        // `refusalOf` reads beside the args.
        case 'model-profile-placement-key':
          return t('api-model-profile-placement-key', args[0] ?? '')
        // Brief 48 (48.9): a save that names a download key; the profile names
        // files, not downloads. No field of this page to mark: the bar tells it.
        case 'model-profile-download-key':
          return t('api-model-profile-download-key')
        // Brief 121: a key sent to the wrong part of the document.
        case 'model-profile-neutral-in-form':
          return t('api-model-profile-neutral-in-form', ...args)
        case 'model-profile-neutral-name':
          return t('api-model-profile-neutral-name', ...args)
        case 'model-profile-engine-key':
          return t('api-model-profile-engine-key', ...args)
        default:
          return undefined
      }
    },
    field: (key, args) => {
      switch (key) {
        case 'not-whole-number-in-range':
        case 'comment-markers':
        case 'not-a-number':
        case 'not-one-of':
        case 'not-json-object':
        case 'min-above-max':
          return args[0]
        case 'fit-target-format':
          return 'fit-target'
        case 'moe-cache-with-tensor-split':
          return 'moe-cache-mib'
        case 'load-on-startup-over-max':
        case 'load-on-startup-unlimited':
          return 'load-on-startup'
        case 'model-profile-no-model':
          return 'model'
        // Brief 14 GD1.11: the reply names the key, `device`, `device-draft` or
        // `mmproj-device`; the GPUs fieldset speaks for `device`.
        case 'device-bad-name':
          return args[0]
        // Brief 19, 19 G.18: the L4 route names the device select in `args[2]`
        // (its args are [profile, instance, key, device]); the reply's `field`
        // answers for it when it carries one.
        case 'model-profile-device-outside':
          return args[2]
        case 'tensor-split-format':
          return 'tensor-split'
        // Brief 22, IP5.7: the key names the setting, and the reply names it too.
        case 'model-profile-placement-key':
          return args[0]
        // Brief 21 TP2, 21 T.12: the card owns the key, so the fallback names it
        // and the page answers on the rule the args point at.
        case 'override-no-pattern':
        case 'override-no-device':
        case 'override-tensor-space':
        case 'override-bad-device':
          return 'override-tensor'
        default:
          return undefined
      }
    },
  }
}

/** The model profile save's keys, beside the shared ones `saveAnswer` reads
 * (145, 146). The 404 text names nothing: the profile is gone (28 V2b.5). */
function modelProfileKey(key: string, args: string[]): SaveAnswer | undefined {
  switch (key) {
    case 'model-profile-changed-elsewhere':
      return { kind: 'changed-elsewhere' }
    case 'no-model-profile-named':
      return { kind: 'failed', text: t('api-no-model-profile-named') }
    // 28 V2b.6: the name is changed with the pencil, never as a setting.
    case 'model-profile-name-key':
      return {
        kind: 'failed',
        text: t('api-model-profile-name-key', args[0] ?? ''),
      }
    // 22 E.6: a listing the bff made on Save failed: the bar's alert, nothing
    // marked in the picker, the edits kept.
    case 'hf-unreachable':
      return { kind: 'failed', text: t('api-hf-unreachable') }
    case 'hf-tool-missing':
      return { kind: 'failed', text: t('api-hf-tool-missing') }
    default:
      return undefined
  }
}

/** What a document save sent back beside the answer (brief 121, MP121.10): the
 * part a refusal is about (`model` for a shared key, else the engine whose call
 * was refused) and the engines whose call had already written. */
type DocumentSave = {
  answer: SaveAnswer
  part: string | undefined
  saved: string[]
}

/** Writes the changed keys of the document (133, MP121.10): the shared keys
 * and, per engine, the keys of its form, and reads the answer by key. */
async function sendDocumentSave(
  id: string,
  revision: string,
  body: { values?: Edits; forms?: Record<string, Edits> },
  instance: (id: string) => string,
): Promise<DocumentSave> {
  let reply
  try {
    reply = await call(
      `/api/profiles/model/${encodeURIComponent(id)}/document`,
      {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ revision, ...body }),
      },
    )
  } catch (e) {
    // The fe's own 120 s limit of a PUT (148, D7).
    return {
      answer: { kind: 'failed', text: sendFailure(e) },
      part: undefined,
      saved: [],
    }
  }
  const named = isRecord(reply.body) ? reply.body : {}
  return {
    answer: saveAnswer(
      reply,
      (key, args) => modelProfileKey(key, args),
      refusalsFor(instance),
    ),
    part: typeof named.part === 'string' ? named.part : undefined,
    saved: Array.isArray(named.saved)
      ? named.saved.filter((one): one is string => typeof one === 'string')
      : [],
  }
}

/** The loaded model profile as a form: the settings of 2e, the two Embeddings
 * controls of 2h.1, the number fields of 2h.4 and the KV cache card of 2h.5
 * editable, and the save bar of the Server page writing the changed keys
 * (criteria 130 to 141, 155 to 157, 164). */
function Content({
  doc,
  offerMtp,
  archUnknown,
  twoEngines,
  store,
  dropped,
  renewals,
  renames,
  renamedDoc,
  onDirty,
  onReload,
  onRenewed,
  onDeleted,
  onMissing,
  onReread,
  onSavedFile,
  nameOf,
  onInstances,
}: {
  doc: ModelProfileDoc
  /** The model file embeds MTP heads (100.3). */
  offerMtp: boolean
  archUnknown: string | null
  /** The node runs two engines (98.11): the prepare for Strata is offered. */
  twoEngines: boolean
  /** The instance list's store: the tags pill reads it when it opens (31 B.4). */
  store: InstancesStore
  /** The edits were dropped by a sign-in as another session (152). */
  dropped: boolean
  /** The rename reads the form has seen, and the latest one (28 V2d.6). */
  renames: number
  renamedDoc: ModelProfileDoc | null
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  onDirty: (dirty: boolean) => void
  /** Reads the model profile again, the edits discarded (145). */
  onReload: () => void
  /** A sign-in in the bar's dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** The delete went through (22 D.3): the page becomes the paragraph saying so. */
  onDeleted: (removed: DeletedFiles | null) => void
  /** The delete found the model profile gone (22 D.6): the read again lands on
   * its paragraph, which takes the focus. */
  onMissing: () => void
  /** The model profile is read again beside the form (22 D.4, 22 D.6, 22 D.7). */
  onReread: () => void
  /** A save went through: the model file's facts are read again (116). */
  onSavedFile: () => void
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
}) {
  const fid = useId()
  // The prepare card of this llama.cpp profile for Strata (99.2): open in place
  // below its button, and the Download panel's signal for the prepare it starts.
  const [prepareOpen, setPrepareOpen] = useState(false)
  const [prepSignal, setPrepSignal] = useState({ count: 0, confirmed: 0 })
  // The Discard's sentence (105.9), kept with the start count it was said at:
  // a later start of a prepare empties it (105.10).
  const [prepStatus, setPrepStatus] = useState({ text: '', count: 0 })
  // MP121.14, MP121.15: the engine whose Remove confirm is open, its answer,
  // and the words of a removal the manager did not confirm in time.
  const [removing, setRemoving] = useState<string | null>(null)
  const [removeRunning, setRemoveRunning] = useState(false)
  const [removeAlert, setRemoveAlert] = useState<AlertWords | null>(null)
  const [removeUnknown, setRemoveUnknown] = useState<string | null>(null)
  // The form a DELETE answered 404 for: the read again says what became of it.
  const [lostForm, setLostForm] = useState<string | null>(null)
  const sendingRemove = useRef(false)
  const prepareButtonId = `${fid}-prepare`
  const prepareRegionId = `${fid}-prepare-region`
  // The prepare adds Strata to a profile that is on llama.cpp alone (brief 121).
  const prepareOffered = twoEngines && doc.llama !== null && doc.strata === null
  // The panel stays once it has been offered: the focus is in it when the Strata
  // part appears.
  const [panel, setPanel] = useState(prepareOffered)
  if (prepareOffered && !panel) setPanel(true)
  // Once the Strata form exists the card is done with: it does not come back,
  // and take the focus, when the form is removed.
  if (prepareOpen && doc.strata !== null) setPrepareOpen(false)
  // A removed Strata form takes the done row of its prepare with it.
  const [strataRemoved, setStrataRemoved] = useState(false)
  /** Closes the card and puts the focus back on its button (99.2). */
  function closePrepare() {
    setPrepareOpen(false)
    document.getElementById(prepareButtonId)?.focus()
  }
  const names = useNames()
  // Brief 88.22, 88.23: the Shadows of the model, its configurations. A model
  // with a Shadow cannot be deleted, and the Used by section lists each one
  // (brief 93, 93.2).
  const shadows = doc.shadows ?? []
  // 85.4: the sentence a model no instance profile lists shows, its {0} the link.
  const [noneBefore, noneAfter] = t('model-profile-placement-none').split('{0}')
  // SL123.8: the no-engine notice, its {0} the link to the list.
  const [engineBefore, engineAfter] = t('model-profile-no-engine-notice').split(
    '{0}',
  )
  // Brief 93, 93.6: the muted line under a configuration's link, its {0} the
  // instance profile's link.
  const [inlineBefore, inlineAfter] = t('model-profile-used-by-inline').split(
    '{0}',
  )
  // Brief 48, CM7d: where the profile was downloaded from, the head's last row.
  const origin = originOf(doc.llama?.origin)
  const [loaded, setLoaded] = useState<Loaded>({
    revision: doc.revision,
    values: doc.values,
  })
  const [draft, setDraft] = useState<Record<string, string>>(doc.values)
  // The box state of the number fields the form edits (156): the text a field
  // holds is kept while its box is ticked, so unticking gives it back.
  const [boxed, setBoxed] = useState<Record<string, Boxed>>(() =>
    numberStates(doc.values),
  )
  const [phase, setPhase] = useState<
    | 'idle'
    | 'saving'
    | 'saved'
    | 'saved-restart'
    | 'saved-restart-ids'
    | 'saved-unfit'
    | 'rebased-clean'
  >('idle')
  // Brief 41: the read again a save that met a change elsewhere makes, and the
  // fields it clashed on (their fresh value, null when gone).
  const [rebasing, setRebasing] = useState(false)
  // 42 NG: the In use boxes the user ticked or unticked since the read (a type
  // absent here follows the read).
  const [ngramBox, setNgramBox] = useState<Record<string, boolean>>({})
  const [clashes, setClashes] = useState<Record<string, string | null>>({})
  // The instances the last save left needing a restart (16 17d.4a): the offer
  // of the Save bar names them, and the next edit or save takes it away; 56
  // RO.1 keeps the ones its buttons sent out of it.
  const offer = useRestartOffer()
  // The Strata form's rows (brief 121): its edits answer the status line and
  // the restart offer as the llama.cpp form's do.
  const strata = useStrataForm(doc.strata?.values ?? {}, () => {
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  })
  // A Strata form that arrives with a read (a prepare added it): its keys are
  // the form's base.
  const [hadStrata, setHadStrata] = useState(doc.strata !== null)
  if (hadStrata !== (doc.strata !== null)) {
    setHadStrata(doc.strata !== null)
    setStrataRemoved(doc.strata === null)
    strata.adopt(doc.strata?.values ?? {})
  }
  // A rename's fresh read (28 V2d.6): its revision is adopted only when its
  // values are the ones the form loaded, else the next save keeps today's 409.
  const [seenRenames, setSeenRenames] = useState(renames)
  if (seenRenames !== renames) {
    setSeenRenames(renames)
    if (
      renamedDoc !== null &&
      sameFileValues(renamedDoc.values, loaded.values) &&
      sameFileValues(renamedDoc.strata?.values ?? {}, strata.loaded)
    )
      setLoaded({ ...loaded, revision: renamedDoc.revision })
  }
  // The rows the last save left unapplied (30 N2.1): shown while the phase is
  // saved-unfit, so the next edit or save takes them away (N2.4).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  // H10.2 (fe/briefs/08-hearth-h10-h11.md): the jump list is closed every time
  // the form mounts, and a save keeps the state it is in: no storage, no
  // memory of a page that is gone.
  const [jumpOpen, setJumpOpen] = useState(false)
  // 23 K.3 to K.5: the cards fold, Assets closed on a first arrival, and the
  // last layout is remembered for the page kind; a save keeps it as it is.
  // The page's unsaved parts (31 A.10): the form's edits and the tag box's
  // text. Leaving asks for either; the Save bar counts the form alone.
  const uid = useId()
  const tagsId = `${uid}-tags`
  const parts = useRef({ form: false, tags: false })
  const reportPart = useCallback(
    (part: 'form' | 'tags', d: boolean) => {
      if (parts.current[part] === d) return
      parts.current[part] = d
      onDirty(parts.current.form || parts.current.tags)
    },
    [onDirty],
  )
  const formDirty = useCallback(
    (d: boolean) => reportPart('form', d),
    [reportPart],
  )
  const tagsDirty = useCallback(
    (d: boolean) => reportPart('tags', d),
    [reportPart],
  )
  // The Sign in of the tag field's writes (31 A.9), as the page's other dialogs.
  const askTags = useSignInDialog(`${tagsId}-add`)
  // Back on the box while the pill is open, else the + (15 C1.10, as the
  // instance page's sign-in).
  const tagsSignedIn = (session: Session) => {
    onRenewed(session)
    const pillOpen = document.getElementById(`${tagsId}-box`) !== null
    askTags.close(`${tagsId}-${pillOpen ? 'box' : 'add'}`)
  }
  // The tags as the page reads them again after a 504 (31 A.8): the document,
  // of which only the tags are taken; the form is not read again.
  const readTags = async (): Promise<string[] | undefined> => {
    const a = await readModelProfile(doc.id)
    return typeof a === 'object' && 'doc' in a ? tagsOf(a.doc.tags) : undefined
  }
  const memory = useCardMemory(
    'model-profile',
    [
      'tags',
      SHARED_CARD,
      'assets',
      ...pageCards()
        .map((card) => card.id)
        .filter((id) => id !== SHARED_CARD),
    ],
    ['assets'],
  )
  /** Opens the card holding a field before the focus goes to it (23 K.6). */
  function reveal(key: string) {
    // Brief 101: the Assets card holds `ple`, which no card of the table has.
    const card = key === 'ple' ? 'assets' : cardIdOfKey(pageCards(), key)
    if (card !== undefined) memory.open(card)
  }
  // The field a save refusal marked (142).
  const fields = useFieldErrors<string>()
  // 22 E, brief 49 (49.1): the Assets card's model source picker is the Model
  // file field alone. The page keeps whether the field was edited (a field not
  // edited holds the saved value, kept), the texts under the field, the
  // picker's status line and alert, and the notice of a download key the read
  // still holds (49.4, 49.9).
  const pickId = useId()
  const savedModel = (loaded.values['model'] ?? '').trim()
  const savedRepo = (loaded.values['hf-repo'] ?? '').trim()
  const savedHfFile = loaded.values['hf-file'] ?? ''
  const savedKind: 'file' | 'hf' | null =
    savedModel !== '' ? 'file' : savedRepo !== '' ? 'hf' : null
  const [fileTouched, setFileTouched] = useState(false)
  // Brief 51 (51.3): the held model-url or docker-repo awaits removal: Remove
  // pressed, nothing sent until Save (51.7), Discard puts it back (51.5).
  const [otherRemoved, setOtherRemoved] = useState(false)
  const [pickErrors, setPickErrors] = useState<{ model?: string }>({})
  const [pickStatus, setPickStatus] = useState('')
  const [pickAlert, setPickAlert] = useState<{
    text: string
    signIn: boolean
  } | null>(null)
  const signInTo = useRef<'folder' | 'quants' | null>(null)
  // The picker whose sign-in is open: the three fields share the one dialog.
  const signInFor = useRef<'model' | 'mmproj' | 'draft'>('model')
  const pickIds = {
    file: `${pickId}-file`,
    list: `${pickId}-list`,
    hf: `${pickId}-hf`,
    show: `${pickId}-show`,
    quant: `${pickId}-quant`,
  }
  const ctl = useModelSource(
    pickIds,
    {
      // The page's picker has the Model file field only (brief 49): only its
      // key takes an error.
      setError: (key, text) =>
        setPickErrors((prev) =>
          key !== 'model'
            ? prev
            : text === undefined && prev.model === undefined
              ? prev
              : { ...prev, model: text },
        ),
      setStatus: setPickStatus,
      setAlert: setPickAlert,
      onSession: (to) => {
        signInTo.current = to
        signInFor.current = 'model'
      },
      openSignIn: () => askSignIn.open(),
      onEdit: () => setFileTouched(true),
      // A folder that lists a saved file has that option picked (22 E.2), for
      // the model, the projector and the draft.
      onFolder: (folder) => {
        if (folder.state !== 'ready') return
        const listed = (saved: string) =>
          folder.rows.some((r) => r.path === saved)
        for (const [one, saved] of [
          [ctl, savedModel],
          [mm.ctl, savedMmproj],
          [draftPick.ctl, savedDraft],
        ] as const)
          if (listed(saved)) one.setPicked((p) => (p === '' ? saved : p))
      },
    },
    memory.isOpen('assets'),
    { text: doc.values['model'] ?? '' },
  )
  // 38 F: the projector and the draft model, read through the same folder.
  // A saved `mmproj-url` is the projector's source (40 F.4): its bound `mmproj`
  // is the bff's own write, not a file the picker holds.
  const heldUrl = (loaded.values['mmproj-url'] ?? '').trim()
  const savedMmproj =
    heldUrl !== '' ? '' : (loaded.values['mmproj'] ?? '').trim()
  const savedDraft = (loaded.values['model-draft'] ?? '').trim()
  const savedDraftRepo = (loaded.values['hf-repo-draft'] ?? '').trim()
  // Brief 49 (49.3): the page reads no repo listing; the download keys the
  // projector holds come from the read (40 F.4, F.12).
  const projectorSide: ProjectorSide = {
    heldUrl,
    noMmproj: (loaded.values['no-mmproj'] ?? '') === 'true',
  }
  const mm = useOptionalPicker({
    kind: 'mmproj',
    parent: ctl,
    savedFile: savedMmproj,
    savedRepo: '',
    projector: projectorSide,
    open: memory.isOpen('assets'),
    onSession: (to) => {
      signInTo.current = to
      signInFor.current = 'mmproj'
    },
    openSignIn: () => askSignIn.open(),
  })
  const draftList: DraftSide = {
    // The file's spec-type, not the draft's: a rebase keeps the user's composed
    // value in the draft, and a Use this value must take the fresh one (40 F.12).
    held: loaded.values['spec-type'] ?? '',
  }
  const draftPick = useOptionalPicker({
    kind: 'draft',
    parent: ctl,
    savedFile: savedDraft,
    savedRepo: savedDraftRepo,
    list: draftList,
    offerMtp,
    open: memory.isOpen('assets'),
    onSession: (to) => {
      signInTo.current = to
      signInFor.current = 'draft'
    },
    openSignIn: () => askSignIn.open(),
  })
  const pickers = [mm, draftPick]
  const anyPickerDirty = pickers.some((p) => p.dirty)
  // The rules of the Vision card, the draft rows and the Speculative card's
  // groups follow the values as edited, before Save (38 F.8, 40 F.12).
  const heldSpec = loaded.values['spec-type'] ?? ''
  const heldEntries = specTypeEntries(heldSpec)
  const unknownHeld = heldEntries.filter(
    (e) => e.startsWith('ngram-') && !NGRAM_TYPES.includes(e),
  )
  const ngramOn = (type: string) =>
    type in ngramBox ? ngramBox[type] === true : heldEntries.includes(type)
  /** 42 NG.4, NG.5: the spec-type as edited, undefined while it is the read's:
   * the draft picker's draft entries (40 F.11), then the held n-gram entries
   * whose box is ticked in the held order, then the boxes ticked anew in the
   * card's order; none left: null. */
  function composedSpec(): string | null | undefined {
    const fromPicker = draftPick.specEdited()
    const base = fromPicker === undefined ? heldSpec : (fromPicker ?? '')
    const draftPart = specTypeEntries(base).filter(
      (e) => !e.startsWith('ngram-'),
    )
    const kept = heldEntries.filter((e) => e.startsWith('ngram-') && ngramOn(e))
    const added = NGRAM_TYPES.filter(
      (e) => ngramOn(e) && !heldEntries.includes(e),
    )
    const next = [...draftPart, ...kept, ...added]
    const same =
      [...next].sort().join(',') === [...heldEntries].sort().join(',')
    if (same) return undefined
    return next.length === 0 ? null : next.join(',')
  }
  const specNow = composedSpec()
  const gateValues = {
    ...loaded.values,
    mmproj: mm.file,
    'model-draft': draftPick.file,
    'hf-repo-draft': draftPick.repo,
    ...(specNow === undefined ? {} : { 'spec-type': specNow ?? '' }),
  }
  // The Drafter and N-gram drafters rows show the spec-type as edited (40 F.12, 42 NG.7).
  // Unedited, the file's value: the read again of a rebase moves `loaded` only.
  const assetDoc = {
    ...doc,
    values: {
      ...doc.values,
      'spec-type':
        specNow === undefined
          ? (loaded.values['spec-type'] ?? '')
          : (specNow ?? ''),
    },
  }
  /** The picker holds a value the saved file is not (22 E.3): the field edited
   * to another file. A kept value, an unedited field, is never a change. */
  const pickerDirty = fileTouched && ctl.picked !== savedModel
  /** The kept line (22 E.2): the saved file the folder does not list. */
  const listedSaved =
    ctl.folder.state === 'ready' &&
    ctl.folder.rows.some((r) => r.path === savedModel)
  const fileKept =
    !fileTouched &&
    savedModel !== '' &&
    !listedSaved &&
    ctl.folder.state !== 'loading'
  /** A source this page cannot change (22 E.2, decision 12). Brief 51
   * (51.1): the notice shows whatever `model` holds, so only a held
   * `hf-repo` takes its place (49.4, brief 51 section 6). */
  const otherSource: [string, string] | null =
    savedRepo !== ''
      ? null
      : ((['model-url', 'docker-repo'] as const)
          .map((key): [string, string] => [key, loaded.values[key] ?? ''])
          .find(([, value]) => value !== '') ?? null)
  /** Brief 51 (51.7): every held key of the two a save nulls, all of them
   * when the removal is pending. */
  const heldOthers = (['model-url', 'docker-repo'] as const).filter(
    (key) => (loaded.values[key] ?? '') !== '',
  )
  /** Brief 51 (51.3, 51.4): the removal is pending: Remove pressed, or a
   * file picked (a pick drops the held key too, 51.4). */
  const otherPending = otherRemoved || (pickerDirty && ctl.picked !== '')
  /** Brief 51 (51.3): the box is marked changed for a pending removal too. */
  const pickerChanged = pickerDirty || otherPending
  /** Brief 49 (49.4, 49.9), brief 51 (51.1, 51.3): the notice above the
   * Model file field, first in the picker's box, the combobox described by
   * it: a held `hf-repo` with no model says Save drops it and where a
   * download starts now; `model-url` or `docker-repo` says every save is
   * refused while it is there, and once the removal is pending says Save
   * removes it. */
  const heldNotice: { id: string; text: string } | null =
    savedKind === 'hf'
      ? {
          id: `${pickId}-download`,
          text: t('model-source-download', savedRepo),
        }
      : otherSource !== null
        ? {
            id: `${pickId}-other`,
            text: otherPending
              ? t('model-source-other-removed', otherSource[0], otherSource[1])
              : t('model-source-other', otherSource[0], otherSource[1]),
          }
        : null
  // A second Save while one runs sends nothing (137).
  const saving = useRef(false)
  const bar = useSaveBarPadding()
  // The bar's Sign in, and the dialog it opens (151).
  const saveId = 'model-profile-save'
  const signInId = `${fid}-sign-in`
  const askSignIn = useSignInDialog(signInId)
  // The restart offer's button that asked for the sign-in (17d review D1): the
  // dialog gives the focus back to it, not to Save changes.
  const offerControl = useRef<string | null>(null)

  // 132: a field is changed when its control's state is not the state the read
  // gave it, so picking the same option, or the extra option of 87 that a read
  // value became, is no change. The number fields count the same way, so the
  // dirtiness and the body of the save come from one function (157).
  const changes = changed()
  // The document read again beside the form (22 D.4): the revision the next
  // save sends is the one that read gave, so it is never refused as stale, and
  // its values are every form's base, the edits staying on top (MP121.10b).
  const [read, setRead] = useState({ id: doc.id, revision: doc.revision })
  // Set by such a read that clashed, for the bar to say so below (MP121.22).
  const [readClashed, setReadClashed] = useState(false)
  if (read.id !== doc.id || read.revision !== doc.revision) {
    setRead({ id: doc.id, revision: doc.revision })
    const clash = layOver(doc, loaded, changes)
    // The lines of an earlier read stay.
    setClashes((c) => ({ ...c, ...clash }))
    const strataClash = strata.follow(doc.strata?.values ?? {})
    if (Object.keys({ ...clash, ...strataClash }).length > 0)
      setReadClashed(true)
  }
  // 42 NG.3: a box changed and not saved marks its row, as long as it differs
  // from the file; the key is the box's own (42 NG.9: no line for a box).
  const boxChanges: Record<string, string> = Object.fromEntries(
    [...NGRAM_TYPES, ...unknownHeld]
      .filter((type) => ngramOn(type) !== heldEntries.includes(type))
      .map((type) => [`spec-type:${type}`, '']),
  )
  // 40 F.12: the Drafter row shows the spec-type the draft picker writes, as edited.
  // 49.6, 49.7: what a save drops of a held download key (49.8) is no edit of
  // its own: the nulls of the download keys, and the spec-type the draft's
  // entries leave with the held `hf-repo-draft`, leave the page clean until the
  // visitor edits. An edit of those keys is a box's or the draft picker's, and
  // a dirty picker counts below.
  const specTouched = Object.keys(boxChanges).length > 0 || draftPick.dirty
  const edits = Object.fromEntries(
    Object.entries(changes).filter(
      ([key, value]) =>
        !(
          (value === null && DROPPED_KEYS.has(key)) ||
          (key === 'spec-type' && !specTouched)
        ),
    ),
  )
  const dirty =
    Object.keys(edits).length > 0 ||
    pickerDirty ||
    anyPickerDirty ||
    strata.dirty
  useDirtyReport(dirty, formDirty)
  useWarnOnLeave(dirty)
  // The bar's alert, with the rule of 2h.4b (198b, 198c, 198g): it knows the
  // form's dirtiness and whether a save is in flight (the flag, not the
  // status: a pick made while the PUT runs sets the status back to idle), so
  // an alert about edits goes with them; and 80.3's marked-fields condition,
  // the save-invalid line living only while a field carries a mark: the three
  // tables of marks the refusal fills, a defined text a mark (an edit drops
  // one, `{ model: undefined }` leaves the key behind).
  const marked =
    Object.values(fields.errors).some((text) => text !== undefined) ||
    Object.values(strata.errors).some((text) => text !== undefined) ||
    pickErrors.model !== undefined ||
    pickers.some((p) =>
      Object.values(p.errors).some((text) => text !== undefined),
    )
  const alerts = useSaveAlert(renewals, dirty, phase === 'saving', marked)
  // The note of a 409 names every row whose line stands; a refusal the bar
  // already shows stays.
  if (readClashed) {
    setReadClashed(false)
    if (alerts.alert === null || alerts.alert.tone === 'note') {
      const lines = Object.fromEntries(
        strataRows()
          .filter((row) => strata.elsewhere(row.key) !== undefined)
          .map((row) => [row.key, strata.loaded[row.key] ?? null]),
      )
      // A picker's line stands from the clash alone, a card row's while its
      // edit does too.
      const pickerKeys = ['model', ...HF_KEYS, ...MM_KEYS, ...DRAFT_KEYS]
      const standing = Object.fromEntries(
        Object.entries(clashes).filter(
          ([key]) => pickerKeys.includes(key) || key in changes,
        ),
      )
      alerts.setAlert(clashNote(standing, lines))
    }
  }

  // The bar's Reload asks before dropping the edits, and the focus goes back
  // to the button when the answer is kept (145).
  const reloadId = `${fid}-reload`
  const askReload = useAsk(dirty, onReload, () =>
    document.getElementById(reloadId)?.focus(),
  )

  // Brief 22, slice 22D: the delete, asked in the page (fe/DESIGN.md 5.2), the
  // way 16 17b has it on a server profile.
  const [confirming, setConfirming] = useState(false)
  const [deleting, setDeleting] = useState(false)
  const [deleteStatus, setDeleteStatus] = useState('')
  const [deleteAlert, setDeleteAlert] = useState<AlertWords | null>(null)
  // The refusal of a delete whose read again takes the delete and its group
  // with it: its words go on living in a paragraph of their own, in the place
  // the delete had (22 D.4, 17b review D2).
  const [refusal, setRefusal] = useState<string | null>(null)
  // The sign-in the delete's alert offers, in a dialog of its own: the page and
  // its group stay behind it (22 D.7).
  const [askingDeleteSignIn, setAskingDeleteSignIn] = useState(false)
  const deleteOpener = useRef<HTMLButtonElement>(null)
  const sendingDelete = useRef(false)
  // CM7c (brief 48): the confirm's files block, read while the confirm is
  // open (48.22 to 48.27).
  const files = useDeleteFiles(confirming ? doc.id : null)
  // Brief 48 designer review D3: while the bar holds the file list it is
  // static, not sticky (the sheet's save-bar-files), so the rows the read
  // answered stay in reach; and the list's arrival scrolls the focused
  // Cancel into view, the bar's strip no longer covering it. Both key on one
  // condition: the fieldset shows when the read answered files (48.24).
  const fileListShown = showsFileList(files)
  useEffect(() => {
    bar.current?.classList.toggle('save-bar-files', fileListShown)
    if (!fileListShown) return
    const cancel = document.getElementById('confirm-cancel')
    if (cancel !== null && document.activeElement === cancel)
      cancel.scrollIntoView?.({ block: 'nearest' })
  }, [fileListShown, bar])
  // 22 D4.10 keeps the bar's Delete always on the bar, switched off with its
  // reason as the description (22 D4.2), never hidden. IP5.6: what switches it
  // off is an instance profile listing the model, the same rule and the same
  // reason the list's row minus carries (IP5.3, `modelProfileDelete.ts`).
  // 88.23: a Shadow holds the model in use; an instance profile that lists the
  // model without one (an older bff's read) holds it too, as the list's − does.
  const inUse = shadows.length > 0 || modelProfileInUse(doc.usedBy)
  const canDelete = !inUse && doc.name !== null

  /** The bar's Delete pressed (22 D4.10): it opens the confirm, and is the
   *  place Cancel and Escape bring the focus back to. A pressed Delete that
   *  cannot act opens nothing, and 23 A2.4: a Delete pressed while the switch
   *  writes opens nothing either. */
  function openDelete() {
    if (!canDelete || sendingRemove.current) return
    setRemoving(null)
    deleteOpener.current = document.getElementById(
      'model-profile-delete',
    ) as HTMLButtonElement | null
    setConfirming(true)
  }

  // 56 RO.2, RO.3: while the offer stands, its sentence names the instances
  // still to restart, and goes empty once every one has (the Save bar's status
  // then shows what a clean form shows, as 44a).
  const status = rebasing
    ? 'rebasing'
    : phase === 'saving'
      ? 'saving'
      : dirty
        ? 'unsaved'
        : offer.ids.length > 0
          ? offer.pending.length > 0
            ? 'saved-restart-ids'
            : 'idle'
          : phase

  /** 196: a jump button goes to the card whose title it carries: the card's
   * heading is the target, named by its id, so the page never moves the focus
   * into a field the user has not asked for, and no hash is written. H10.4:
   * the list it was picked from closes first, the close committed to the DOM
   * (flushSync) before the heading is focused and scrolled, so the closed
   * list is not left above a heading already at the top of the page. H11a.6:
   * the card that opens behind a disclosure is opened by the same commit, so
   * the user lands on the content they asked for: a card already open stays
   * open, and the other jumps leave Assets as it is. */
  function jump(id: string) {
    const h3 = document.getElementById(id)
    if (h3 === null) return
    flushSync(() => {
      setJumpOpen(false)
      const card = id.slice(cardHeadingId('').length)
      memory.show(card)
      strata.cards.show(card)
    })
    h3.focus()
    h3.scrollIntoView()
  }

  /** One control picked: the value it now holds, in the draft. The pick ends
   * the message the last save left in the bar: what is on screen is what the
   * bar speaks of now, and a field picked back to the saved state is clean
   * with nothing said about it (138). */
  function edit(key: string, value: string) {
    setDraft((d) => ({ ...d, [key]: value }))
    // 142: the edit answers the refusal that named this field, its own error
    // only: the bar's alert stays for the rest to read.
    fields.clear(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    // 56 RO.5: the edit answers the restart offer, unless it is mid-flight.
    offer.edited()
  }

  /** Brief 51 (51.3): Remove of a held model-url or docker-repo. Sends
   * nothing: the pending removal is an edit like any other, and Discard puts
   * it back (51.5, choice 2). The focus moves to the Model file combobox,
   * the next step: the section needs a model file once the key is gone
   * (choice 3), and the combobox now reads the pending text. */
  function removeOther() {
    setOtherRemoved(true)
    // 56 RO.5: the removal is an edit, and answers the restart offer.
    offer.edited()
    document.getElementById(pickIds.file)?.focus()
  }

  /** 42 NG.2: a box ticks its n-gram type. Its group follows at once; nothing is
   * sent and the focus stays on the box. */
  function tickNgram(type: string) {
    const next = !ngramOn(type)
    setNgramBox((p) => ({ ...p, [type]: next }))
    fields.clear(`spec-type:${type}`)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** A number field's box (156): the tick keeps the text the input held, and an
   * input that comes back empty takes the focus, so it is written before the
   * rest of the page is read (the mechanics in `boxed.ts`). */
  function tickBoxed(key: string, ticked: boolean) {
    const b = boxed[key]
    if (b === undefined) return
    tickBox(
      b,
      ticked,
      (next) => setBoxed((p) => ({ ...p, [key]: next })),
      fieldControl(key),
      'when-empty',
    )
    fields.clear(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** What the user typed in a number field. The box is unticked, that being the
   * only state in which its input is writable. */
  function textBoxed(key: string, text: string) {
    setBoxed((p) => ({ ...p, [key]: { ticked: false, text } }))
    fields.clear(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** The changed keys as the body of 133 spells them. A number field with its
   * box ticked is a key to remove, and a key the file never had is sent as
   * nothing; with the box unticked, the field sends the number its text holds
   * (157). A text field is changed when the text it would send differs from
   * the loaded value (a key the file lacks is loaded as nothing): the sent
   * text is the typed text trimmed, so spaces typed into a key the file lacks
   * and a trailing space on an unchanged value leave the form clean, and an
   * emptied text is the key's removal when the file had the key (132, 133,
   * 166). The rows are those of the cards the page draws, so a key that moved
   * to the instance profile has no row and is never part of a save (brief 22,
   * IP5 review A1). */
  function changed(): Record<string, string | null> {
    const values: Record<string, string | null> = {}
    for (const row of pageEditableRows()) {
      const state = selectState(row, draft)
      if (state === selectState(row, loaded.values)) continue
      values[row.key] = selectSend(row, state)
    }
    for (const row of pageCheckboxRows()) {
      // 2h.8's 185: an invalid `fit` is a state of its own, so a click off it
      // is a change even when the box ends at the state an `off` value shows.
      const state = checkboxDirty(row, draft)
      if (state === checkboxDirty(row, loaded.values)) continue
      values[row.key] = checkboxSend(row, checkboxState(row, draft))
    }
    // 2h.7's 179: a device select at the empty option is the key's removal.
    for (const row of pageDeviceRows()) {
      const state = deviceState(row, draft)
      if (state === deviceState(row, loaded.values)) continue
      values[row.key] = deviceSend(state)
    }
    const was = numberStates(loaded.values)
    for (const row of pageBoxedRows()) {
      const b = boxed[row.key]
      if (b === undefined) continue
      if (b.ticked) {
        if (loaded.values[row.key] !== undefined) values[row.key] = null
      } else if (
        b.text !== was[row.key]?.text ||
        // Unticked from words with nothing typed is a change (108e).
        (row.words !== undefined && was[row.key]?.ticked === true)
      ) {
        values[row.key] = boxedSend(row, b)
      }
    }
    for (const row of pageTextRows()) {
      const send = textSend(draft[row.key] ?? '')
      if (send === (loaded.values[row.key] ?? null)) continue
      values[row.key] = send
    }
    // 22 E.4, brief 49 (49.5, 49.8): the file pick, only while the picker is
    // dirty; a pick clears the held `hf-repo`, for a section left with no model
    // would be refused. Every save drops the held `hf-file` too (49.8).
    if (pickerDirty && ctl.picked !== '') {
      values['model'] = ctl.picked
      if (savedRepo !== '') values['hf-repo'] = null
    }
    // Brief 51 (51.4, 51.7): a pending removal of the held source nulls
    // every held key of the two, with the pick or without it.
    if (otherPending) for (const key of heldOthers) values[key] = null
    if (savedHfFile !== '') values['hf-file'] = null
    for (const p of pickers) Object.assign(values, p.changes())
    // 42 NG: the picker and the boxes share one spec-type, never two views.
    const spec = composedSpec()
    if (spec === undefined) delete values['spec-type']
    else values['spec-type'] = spec
    return values
  }

  // The edits as the last render had them, for a read again that lands after
  // them (brief 41): a page edit made while the read runs counts.
  const view = useRef({ changed, loaded })
  useEffect(() => {
    view.current = { changed, loaded }
  })

  /** Brief 41: a fresh document becomes the base and the edits `mine` stay on
   * top, for a save that met a change elsewhere and for a read again beside the
   * form. Answers the keys that clashed with those edits. */
  function layOver(
    fresh: ModelProfileDoc,
    base: Loaded,
    mine: Edits,
  ): Record<string, string | null> {
    const mineSpec = mine['spec-type']
    // The generic clash is the keys but spec-type, which the two below split.
    const others: Edits = { ...mine }
    delete others['spec-type']
    const clash = clashesOf(base.values, fresh.values, others)
    // 42 NG.9: the picker clashes on its draft entries only; each box that the
    // user changed keeps its state, and clashes when the file changed its type.
    const draftOnly = (v: string | null | undefined) =>
      specTypeEntries(v ?? '')
        .filter((e) => !e.startsWith('ngram-'))
        .join(',')
    // The picker clashes only when the user edited it: an untouched picker
    // follows the fresh file (42 NG.9, round 2).
    const pickEdited = draftPick.specEdited() !== undefined
    const draftClash = clashesOf(
      { 'spec-type': draftOnly(base.values['spec-type']) },
      { 'spec-type': draftOnly(fresh.values['spec-type']) },
      pickEdited && mineSpec !== undefined
        ? { 'spec-type': draftOnly(mineSpec) }
        : {},
    )
    if ('spec-type' in draftClash)
      clash['spec-type'] = fresh.values['spec-type'] ?? null
    // 42 NG.9: a box the user changed keeps its state; a box not changed
    // follows the fresh file. No box shows a line, so none is named in the bar.
    const baseEntries = specTypeEntries(base.values['spec-type'] ?? '')
    const userTypes = [...NGRAM_TYPES, ...unknownHeld].filter(
      (type) => ngramOn(type) !== baseEntries.includes(type),
    )
    setLoaded({ revision: fresh.revision, values: fresh.values })
    setDraft(applyEdits(fresh.values, mine))
    setBoxed(numberStates(applyEdits(fresh.values, mine)))
    setNgramBox(
      Object.fromEntries(userTypes.map((type) => [type, ngramOn(type)])),
    )
    return clash
  }

  /** The rows a clash may name, in page order: the pickers' keys follow the
   * model file's (41 F1.5, 40 F.13). */
  function clashRows() {
    return [
      { key: 'model', label: t('model-profile-model-file') },
      ...HF_KEYS.map((key) => ({ key, label: t('model-profile-hf-repo') })),
      ...MM_KEYS.map((key) => ({ key, label: MMPROJ })),
      ...DRAFT_KEYS.map((key) => ({
        key,
        label: t('model-profile-draft-model'),
      })),
      ...rowsOf(pageCards()),
    ]
  }

  /** The bar's note naming the clashed rows of every part. */
  function clashNote(
    clash: Record<string, string | null>,
    strataClash: Record<string, string | null>,
  ) {
    return {
      text: t(
        'save-rebased-clash',
        [
          clashLabels(clashRows(), clash),
          clashLabels(strataRows(), strataClash),
        ]
          .filter((one) => one !== '')
          .join(', '),
      ),
      tone: 'note' as const,
    }
  }

  /** Brief 41 (F1.1 to F1.12): a save met a change elsewhere. The model profile
   * is read again, the form keeps its edits on top of the fresh values, and the
   * bar says what happened. Nothing is saved here. Brief 121 (MP121.10): a
   * refusal after a form was written reads it again `quiet`ly: the fresh
   * document is the base and the edits stay on top, and the marks, the bar and
   * the focus are the refusal's. */
  async function rebase(quiet = false) {
    saving.current = true
    setRebasing(true)
    const a = await readModelProfile(doc.id)
    saving.current = false
    setRebasing(false)
    if (a === 'signed-out' || a === 'revoked') {
      alerts.sessionEnded(a === 'revoked')
      return
    }
    if (!('doc' in a)) {
      if (!quiet)
        alerts.setAlert(
          a.error === 'not-found'
            ? { text: t('api-no-model-profile-named') }
            : { text: t('save-rebase-failed'), action: 'reload' },
        )
      return
    }
    const { changed: edits, loaded: base } = view.current
    const mine: Edits = edits()
    // Clean: edits were there and every one now equals the fresh value (F1.9).
    const clean =
      (Object.keys(mine).length > 0 || strata.dirty) &&
      !stillEdited(a.doc.values, mine) &&
      !stillEdited(a.doc.strata?.values ?? {}, strata.changes)
    const rows = clashRows()
    let strataFirst: ReturnType<typeof strataRows>[number] | undefined
    let first: (typeof rows)[number] | undefined
    let pickerFocus: string | null = null
    flushSync(() => {
      const clash = layOver(a.doc, base, mine)
      const strataClash = strata.rebase(a.doc.strata?.values ?? {}, quiet)
      strataFirst = strataRows().find((row) => row.key in strataClash)
      first = rows.find((row) => row.key in clash)
      // The first clash of a picker takes the focus on its control: the Model file
      // combobox for the model and the download pair (brief 49: their line sits
      // under that field), else the checked radio of the projector or the draft
      // (40 F.13).
      // A pending removal (brief 51, 51.3) does not survive the rebase: the
      // fresh read decides whether the box stays marked.
      setOtherRemoved(false)
      pickerFocus =
        first === undefined
          ? null
          : first.key === 'model' || HF_KEYS.includes(first.key)
            ? pickIds.file
            : MM_KEYS.includes(first.key)
              ? radioId(mm.ids, mm.source)
              : DRAFT_KEYS.includes(first.key)
                ? radioId(draftPick.ids, draftPick.source)
                : null
      setClashes(quiet ? {} : clash)
      if (quiet) return
      fields.set({})
      strata.setErrors({})
      setPhase(clean ? 'rebased-clean' : 'idle')
      alerts.setAlert(
        clean
          ? null
          : first === undefined && strataFirst === undefined
            ? { text: t('save-rebased'), tone: 'note' }
            : clashNote(clash, strataClash),
      )
      // The picker is the Assets card's: opened before the focus lands, so the
      // control is on screen when focusControl measures it.
      if (pickerFocus !== null) memory.open('assets')
    })
    if (quiet) return
    if (pickerFocus !== null) {
      focusControl(document.getElementById(pickerFocus))
    } else if (first !== undefined) {
      reveal(first.key)
      focusField(first.key)
    } else if (strataFirst !== undefined) {
      strata.focusField(strataFirst.key)
    }
  }

  /** Brief 41 (F1.7): "Use this value" takes the fresh value of a key; the
   * other edits stay on the form. */
  function useElsewhere(key: string) {
    const others: Edits = { ...changes }
    delete others[key]
    flushSync(() => {
      const values = applyEdits(loaded.values, others)
      setDraft(values)
      setBoxed(numberStates(values))
      setClashes((c) => {
        const next = { ...c }
        delete next[key]
        return next
      })
      fields.clear(key)
    })
    focusField(key)
  }

  /** Brief 41 (F1.7, D1): "Use this value" on the model file: the picker goes
   * back to the fresh file, so the next Save does not send the pick. */
  function takeMainElsewhere() {
    flushSync(() => {
      setFileTouched(false)
      setPickErrors({})
      setPickStatus('')
      setPickAlert(null)
      ctl.reset({ text: loaded.values['model'] ?? '' })
      setClashes((c) => withoutKeys(c, ['model', ...HF_KEYS]))
    })
    document.getElementById(pickIds.file)?.focus()
  }

  /** "Use this value" on a projector or a draft (40 F.14): the picker goes back
   * to the fresh values, its keys leave the clash, the checked radio takes the
   * focus. */
  function takeOptionalElsewhere(keys: string[], picker: OptionalPicker) {
    flushSync(() => {
      picker.reset()
      setClashes((c) => withoutKeys(c, keys))
    })
    document.getElementById(radioId(picker.ids, picker.savedKind))?.focus()
  }

  /** A line under a field or a picker while one of its keys clashed (40 F.13):
   * the fresh values of its keys the file holds, `key = value`, or none. */
  function clashLine(
    keys: string[],
    id: string,
    onUse: () => void,
  ): ElsewhereProp | undefined {
    if (!keys.some((key) => key in clashes)) return undefined
    const held = keys.flatMap((key) =>
      loaded.values[key] ? [`${key} = ${loaded.values[key]}`] : [],
    )
    return {
      id,
      value: held.length === 0 ? null : held.join(', '),
      onUse,
    }
  }

  /** Brief 49 (49.1): the model file's line under its field while one of the
   * three keys it owns clashed (D1, 40 F.13): the first clashing key's fresh
   * value, or none. */
  const pickElsewhere = (() => {
    const key = ['model', ...HF_KEYS].find((one) => one in clashes)
    return key === undefined
      ? undefined
      : {
          id: `${pickIds.file}-elsewhere`,
          value: clashes[key] ?? null,
          onUse: () => takeMainElsewhere(),
        }
  })()
  /** The projector's and the draft's lines (40 F.13, F.14). */
  const mmElsewhere = clashLine(MM_KEYS, `${mm.ids.file}-elsewhere`, () =>
    takeOptionalElsewhere(MM_KEYS, mm),
  )
  const draftElsewhere = clashLine(
    DRAFT_KEYS,
    `${draftPick.ids.file}-elsewhere`,
    () => takeOptionalElsewhere(DRAFT_KEYS, draftPick),
  )

  /** Save changes: the bar of 135 to 149. */
  async function save() {
    // A second Save while one runs sends nothing (137).
    if (saving.current) return
    // 157, 166, 185: every enabled number field whose box is unticked, every
    // text field with a text that is not empty, and every editable checkbox
    // holding a value the engine refuses, is checked, changed or not (the
    // manager checks the whole section anyway). 176: a field a rule locks
    // right now is checked too when its draft differs from the loaded value,
    // because the save sends that draft; a locked field that still holds the
    // loaded value is sent as it is and stays unchecked, by the gate that
    // disables it. A failure marks its field, tells the bar, and puts the
    // focus on the first failing control in the order the fields are on
    // screen: for a row a rule locks, on the control the rule follows.
    // Nothing is sent, and the bar keeps saying what is not saved.
    const failures = checkRows()
      .filter(
        (row) =>
          !ruleLocked(row, draft, gateValues, boxed, factsRead(undefined)) ||
          row.key in changes,
      )
      .map(
        (row) =>
          [
            row,
            row.kind === 'number'
              ? numberError(row, boxed[row.key])
              : row.kind === 'text'
                ? textError(row, draft[row.key] ?? '')
                : checkboxError(row, draft),
          ] as const,
      )
      .filter((one): one is [CheckedRow, string] => one[1] !== undefined)
    // 22 E.5, brief 49 (49.5), brief 51 (51.6): the Model file field says so
    // when nothing is picked and the picker is dirty, or while the read holds
    // an `hf-repo` and no file is picked, also when only other fields were
    // edited; a kept value never, and a pending removal of the held source
    // with no model saved is the same refusal; a saved model needs no new pick.
    const pickMark =
      ctl.picked === '' &&
      (pickerDirty || savedRepo !== '' || (otherPending && savedModel === ''))
        ? t('field-error-pick-file')
        : undefined
    const optionalMarks = pickers.map((p) => p.marks())
    const pickFails =
      pickMark !== undefined ||
      optionalMarks.some(
        (m) =>
          m.model !== undefined || m.hf !== undefined || m.list !== undefined,
      )
    // The Strata form's checks (98c.6), made with the llama.cpp form's: the
    // first failure in page order takes the focus, the Strata part last.
    // An unavailable engine's form is read only, so it is not checked
    // (MP121.10b).
    const strataFailures = strataFrozen ? [] : strata.failures()
    if (failures.length > 0 || pickFails || strataFailures.length > 0) {
      const first = failures[0]
      // Rendered first, so the focused control is announced with its error.
      flushSync(() => {
        alerts.setAlert({ text: t('save-invalid') })
        fields.set(
          Object.fromEntries(failures.map(([row, error]) => [row.key, error])),
        )
        strata.setErrors(Object.fromEntries(strataFailures))
        setPickErrors(pickMark === undefined ? {} : { model: pickMark })
        pickers.forEach((p, at) => p.setErrors(optionalMarks[at]!))
        // The picker is the Assets card's: opened before the focus lands.
        if (first === undefined && pickFails) memory.open('assets')
      })
      if (first === undefined && !pickFails) {
        strata.focusField(strataFailures[0]![0])
        return
      }
      if (first === undefined) {
        const at = optionalMarks.findIndex(
          (m) =>
            m.model !== undefined || m.hf !== undefined || m.list !== undefined,
        )
        const target =
          pickMark !== undefined
            ? pickIds.file
            : optionalMarks[at]!.model !== undefined
              ? pickers[at]!.ids.file
              : optionalMarks[at]!.list !== undefined
                ? radioId(pickers[at]!.ids, pickers[at]!.source)
                : pickers[at]!.ids.hf
        // Brief 50, 50.7: a control inside the picker's box is focused after
        // the box scrolls to its top, so the notice above stays in view.
        focusControl(document.getElementById(target))
        return
      }
      reveal(first[0].key)
      const locked = ruleLocked(
        first[0],
        draft,
        gateValues,
        boxed,
        factsRead(undefined),
      )
      // 42 NG.6: a field of an unticked n-gram group is answered at its box.
      // 74 NP.7: the group shows the refused line (the strings key
      // model-profile-ngram-group-refused) under its head line, and the box
      // describes it before the field's error.
      const box = locked ? ngramBoxKeyOf(first[0].key) : undefined
      if (box !== undefined) focusControl(fieldControl(box))
      else focusFailure(first[0], locked)
      return
    }
    if (!dirty) return
    const sent = draft
    const sentBoxed = boxed
    const sentStrata = strata.draft
    const values = changes
    const strataValues = strata.changes
    // MP121.10: the shared keys go as the profile's own, and each form the
    // profile has gets its changed keys; a form with none is not sent.
    const shared: Edits = {}
    const own: Edits = {}
    for (const [key, value] of Object.entries(values))
      (SHARED_KEYS.includes(key) ? shared : own)[key] = value
    const forms: Record<string, Edits> = {}
    if (doc.llama !== null && Object.keys(own).length > 0)
      forms['llama.cpp'] = own
    if (doc.strata !== null && Object.keys(strataValues).length > 0)
      forms['strata'] = strataValues
    saving.current = true
    setPhase('saving')
    alerts.setAlert(null)
    fields.set({})
    strata.setErrors({})
    // 56 RO.5: a new save clears the restart offer's context, as the phase
    // move does today; the answer sets a fresh one.
    offer.answer([])
    const { answer, part, saved } = await sendDocumentSave(
      doc.id,
      loaded.revision,
      {
        ...(Object.keys(shared).length > 0 ? { values: shared } : {}),
        ...(Object.keys(forms).length > 0 ? { forms } : {}),
      },
      nameOf,
    )
    saving.current = false
    if (answer.kind === 'saved') {
      const next = {
        revision: answer.revision,
        values: applied(loaded.values, values),
      }
      setLoaded(next)
      // What was sent is the clean state now. An edit made during the PUT
      // stays on screen, dirty against the new loaded values (01's 33b). The
      // box memory is reset with it, so a key the save removed comes back
      // empty (156).
      setDraft((d) => (d === sent ? next.values : d))
      // What was saved is the picker's saved value now (22 E.3).
      setFileTouched(false)
      setPickErrors({})
      pickers.forEach((p) => p.saved())
      setBoxed((b) => (b === sentBoxed ? numberStates(next.values) : b))
      setClashes({})
      setNgramBox({})
      strata.saved(sentStrata, strataValues)
      offer.answer(answer.restart)
      setUnfit(answer.unfit)
      setPhase(
        answer.restart.length > 0
          ? 'saved-restart-ids'
          : answer.running
            ? 'saved-restart'
            : answer.unfit.length > 0
              ? 'saved-unfit'
              : 'saved',
      )
      // Brief 51 (51.7): a save that carried the removal of a held source
      // reads the document again beside the form, as the delete's read again
      // does (22 D.4), so the page shows what the manager holds. An ordinary
      // save reads nothing again (2h.138).
      if (values['model-url'] === null || values['docker-repo'] === null)
        onReread()
      onSavedFile()
      return
    }
    setPhase('idle')
    // MP121.10: a call that wrote before the answer came leaves the document
    // changed under the page: it is read again and is the base, the edits stay
    // on top, so what was written stops counting as changed. The refusal, its
    // mark and its focus stay.
    if (
      saved.length > 0 &&
      answer.kind !== 'changed-elsewhere' &&
      answer.kind !== 'signed-out' &&
      answer.kind !== 'revoked'
    )
      await rebase(true)
    switch (answer.kind) {
      // The session's answers: the bar's alert with Sign in after it, the
      // edits kept (151, 153).
      case 'signed-out':
        alerts.sessionEnded(false)
        return
      case 'revoked':
        alerts.sessionEnded(true)
        return
      case 'changed-elsewhere':
        await rebase()
        return
      case 'refused': {
        // MP121.10: the Strata form's refusal marks its own row, `part` telling
        // it from the llama.cpp form's key of the same name.
        if (part === 'strata') {
          const row = strata.refused(answer.key, answer.field)
          flushSync(() => {
            alerts.setAlert({ text: t('save-refused', answer.text) })
            if (row !== undefined) strata.setErrors({ [row]: answer.text })
          })
          if (row !== undefined) strata.focusField(row)
          return
        }
        // 42 NG.8: a refusal of spec-type is the box's: the first unknown entry
        // ticked, else the first ticked box, else ngram-mod's.
        if (answer.field === 'spec-type') {
          const box =
            unknownHeld.find((e) => ngramOn(e)) ??
            NGRAM_TYPES.find((e) => ngramOn(e)) ??
            'ngram-mod'
          flushSync(() => {
            memory.open('speculative-decoding')
            alerts.setAlert({ text: t('save-refused', answer.text) })
            fields.set({ [`spec-type:${box}`]: answer.text })
          })
          focusControl(fieldControl(`spec-type:${box}`))
          return
        }
        // 22 E.6: a refusal that names the picker's field opens the Assets
        // card, marks that field with its text and says save-refused in the bar.
        // 38 F.9: the projector's and the draft's own fields, each under its
        // picker, the focus on the control the refusal is about.
        const optional =
          answer.field === 'mmproj'
            ? mm
            : answer.field === 'model-draft' || answer.field === 'hf-repo-draft'
              ? draftPick
              : null
        if (optional !== null) {
          const slot = answer.field === 'hf-repo-draft' ? 'hf' : 'model'
          flushSync(() => {
            memory.open('assets')
            alerts.setAlert({ text: t('save-refused', answer.text) })
            optional.setErrors({ [slot]: answer.text })
            optional.setStatus('')
          })
          // 100.7: the file field is hidden while the MTP radio is checked, so
          // the focus goes to that radio.
          const target =
            slot === 'hf'
              ? optional.ids.hf
              : optional.source === 'mtp'
                ? radioId(optional.ids, 'mtp')
                : optional.ids.file
          focusControl(document.getElementById(target))
          if (answer.key === 'model-profile-model-not-listed')
            void ctl.readFolder()
          return
        }
        const named =
          answer.field === 'model'
            ? 'model'
            : answer.field === 'hf-repo'
              ? 'hf'
              : answer.field === 'hf-file'
                ? 'quants'
                : null
        if (named !== null) {
          flushSync(() => {
            memory.open('assets')
            alerts.setAlert({ text: t('save-refused', answer.text) })
            setPickErrors({ [named]: answer.text })
            setPickStatus('')
          })
          const target =
            named === 'model'
              ? document.getElementById(pickIds.file)
              : named === 'hf'
                ? document.getElementById(pickIds.hf)
                : document.querySelector<HTMLElement>(
                    `input[name="${pickIds.quant}"]`,
                  )
          focusControl(target)
          // The folder changed under the pick: the list is read again.
          if (answer.key === 'model-profile-model-not-listed')
            void ctl.readFolder()
          return
        }
        // Brief 22, IP5.7: a setting that moved has no field on this page to
        // mark, and the sentence carries its name, so the bar says the sentence
        // as it is, with no wrapper.
        const placement =
          answer.key === 'model-profile-placement-key'
            ? t('api-model-profile-placement-key', answer.field ?? '')
            : null
        // 142 to 144: a 422 whose key the table knows marks its field and is
        // told in the bar; a field this page does not render is only told there.
        const field =
          answer.field !== undefined && fieldControl(answer.field) !== null
            ? answer.field
            : undefined
        // 198a: a field whose control and box are both disabled keeps
        // the focus on Save changes (144) and its mark on the field: the alert
        // names the field and the card it sits on, so the user knows where.
        const place = field === undefined ? null : fieldPlace(field)
        const at =
          placement !== null ||
          place === null ||
          field === undefined ||
          fieldTakesFocus(field)
            ? null
            : t('save-refused-at', answer.text, place.label, place.card)
        // Rendered first, so the focused control is announced with its error.
        const text = placement ?? answer.text
        flushSync(() => {
          alerts.setAlert({ text: at ?? placement ?? t('save-refused', text) })
          if (field !== undefined) fields.set({ [field]: text })
        })
        if (field !== undefined) {
          reveal(field)
          // 43 1.7: a field of an unticked n-gram group is answered at its box.
          const box = fieldTakesFocus(field) ? undefined : ngramBoxKeyOf(field)
          if (box !== undefined) focusControl(fieldControl(box))
          else focusField(field)
        }
        return
      }
      case 'failed':
        alerts.setAlert({ text: answer.text })
    }
  }

  /** A sign-in in the bar's dialog (152): the dialog closes, the alert goes,
   * focus on Save changes, the edits stay. For another session the page reads
   * the model profile again and this form goes with it. The restart offer's
   * Sign in is the exception: the focus goes back to the button whose restart
   * was refused (17d review D1). */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    setPickAlert(null)
    const offer = offerControl.current
    offerControl.current = null
    // The picker's own sign-in (22 P.10): the folder is read again, or the
    // focus goes back to Show quants.
    const to = signInTo.current
    signInTo.current = null
    for (const p of pickers) p.setAlert(null)
    if (to === 'folder') void ctl.readFolder()
    const ids =
      signInFor.current === 'model'
        ? pickIds
        : signInFor.current === 'mmproj'
          ? mm.ids
          : draftPick.ids
    askSignIn.close(
      offer ??
        (to === 'quants' ? ids.show : to === 'folder' ? ids.file : saveId),
    )
  }

  /** Cancel, or Escape: the group goes and the focus returns to the opener.
   * While the delete runs nothing closes: the group, its question and its
   * status line stay as they are and the focus does not move (22 D.3, 17b
   * review R1). */
  function closeConfirm() {
    if (sendingDelete.current) return
    setConfirming(false)
    setDeleteAlert(null)
    setDeleteStatus('')
    setRefusal(null)
    deleteOpener.current?.focus()
  }

  /** The delete (22 D.3): `DELETE` of the model profile, its answers 22 D.4 to
   * 22 D.7. The words are the list delete's (`deleteRow`, 22 D4.7): the page
   * only says where each answer goes on this page, the group, the bar's own
   * paragraph, and the page that says the profile is gone. */
  async function doDelete() {
    if (sendingDelete.current) return
    sendingDelete.current = true
    setDeleting(true)
    setDeleteAlert(null)
    setRefusal(null)
    setDeleteStatus(t('confirm-deleting'))
    const answer = await deleteRow(
      `/api/profiles/model/${encodeURIComponent(doc.id)}`,
      files.query(),
    )
    sendingDelete.current = false
    setDeleting(false)
    setDeleteStatus('')
    if (answer.kind === 'done') {
      // The model profile is gone: the page is the paragraph saying so (22
      // D.3), with what the delete removed beside it (brief 48, 48.30).
      onDeleted(removedFiles(answer.body))
      return
    }
    if (answer.kind === 'group') {
      // The group keeps the words and the verb stays active (22 D.5).
      setDeleteAlert({
        text: answer.text,
        signIn: answer.signIn,
        profiles: answer.profiles,
      })
      // A Shadow added since the read (88.23): the read again shows it.
      if (answer.reread === true) onReread()
      // A file shared meanwhile: the files are read again, its box disabled,
      // the focus stays on Delete (48.31).
      if (answer.shared === true) files.reread()
      return
    }
    if (answer.focus === 'row') {
      // The manager refused and the opener stays: the words go on living in the
      // bar's own paragraph, and the read again shows what it refuses now (22
      // D.4, 22 D4.7, 22 D4.11). The Delete stays, switched off, and takes the
      // focus (22 D4.11).
      setRefusal(answer.text)
      setConfirming(false)
      setDeleteAlert(null)
      onReread()
      deleteOpener.current?.focus()
      return
    }
    // The model profile is gone, or the manager did not answer in time: the
    // read again shows the page that says so, and that page's paragraph takes
    // the focus (22 D.6, 22 D.7, 17b review D2).
    setDeleteAlert({ text: answer.text, signIn: false })
    onMissing()
    onReread()
  }

  function openRemove(engine: string) {
    if (sendingRemove.current || sendingDelete.current) return
    setConfirming(false)
    setRemoveAlert(null)
    setRemoveUnknown(null)
    setLostForm(null)
    setRemoving(engine)
  }

  /** Cancel or Escape (MP121.15): the focus returns to the opener. */
  function closeRemove() {
    if (sendingRemove.current) return
    const engine = removing
    setRemoving(null)
    document.getElementById(`model-profile-remove-${engine}`)?.focus()
  }

  // An edit made under the open confirm closes it: no remove races a save. A
  // confirm that holds a failure's words stays, its verb switched off. A read
  // that leaves one form closes it too: the last form is never removed.
  if (
    removing !== null &&
    !removeRunning &&
    ((dirty && removeAlert === null) ||
      doc.llama === null ||
      doc.strata === null)
  )
    setRemoving(null)

  // The profile is still there without the form of the 404: it says so.
  if (
    lostForm !== null &&
    (lostForm === STRATA ? doc.strata : doc.llama) === null
  ) {
    setLostForm(null)
    setRemoveUnknown(
      t('model-profile-form-removed', doc.name ?? doc.id, engineName(lostForm)),
    )
  }
  // The words of a removal that stand outside the parts take the focus.
  useEffect(() => {
    if (removeUnknown !== null)
      document.getElementById('model-profile-remove-unknown')?.focus()
  }, [removeUnknown])

  async function doRemove() {
    const engine = removing
    if (engine === null || sendingRemove.current || dirty) return
    sendingRemove.current = true
    setRemoveRunning(true)
    setRemoveAlert(null)
    const answer = await deleteRow(
      `/api/profiles/model/${encodeURIComponent(doc.id)}/forms/${engine}`,
      '',
      {
        'model-profile-assigned': (args) =>
          t('api-model-profile-form-assigned', ...args),
      },
    )
    sendingRemove.current = false
    setRemoveRunning(false)
    if (answer.kind === 'done') {
      setRemoving(null)
      setPrepStatus({
        text: t(
          'model-profile-form-removed',
          doc.name ?? doc.id,
          engineName(engine),
        ),
        count: prepSignal.count,
      })
      document.getElementById('page-heading')?.focus()
      onReread()
      return
    }
    if (answer.kind === 'group') {
      setRemoveAlert({ text: answer.text, signIn: answer.signIn })
      // The read again shows what the refusal names.
      if (answer.reread === true) onReread()
      return
    }
    // The read again may take the part away, so the words of a timeout or of a
    // 404 stand outside it.
    setRemoving(null)
    if (answer.provisional)
      setRemoveUnknown(
        t(
          'model-profile-remove-form-unknown',
          doc.name ?? doc.id,
          engineName(engine),
        ),
      )
    else {
      // The heading holds the focus until the read again has its words.
      document.getElementById('page-heading')?.focus()
      setLostForm(engine)
      onMissing()
    }
    onReread()
  }

  /** A sign-in in the delete's dialog (22 D.7): the page keeps what it holds,
   * the group stays open and the focus returns to the verb; nothing is sent
   * again. */
  function signedInDelete(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setAskingDeleteSignIn(false)
      if (kept) {
        setDeleteAlert(null)
        setRemoveAlert(null)
      }
    })
    if (!kept) return
    document.getElementById('confirm-delete')?.focus()
  }

  function closeDeleteSignIn() {
    flushSync(() => setAskingDeleteSignIn(false))
    document.getElementById('confirm-delete')?.focus()
  }

  /** Discard: the controls back to the loaded state, the field marks and the
   * status cleared, focus untouched (136). The bar's alert is left to
   * `useSaveAlert`: Discard is one more route to a clean form, so an alert with
   * an answer button stays and one without goes with the edits (198d). */
  function discard() {
    if (saving.current || !dirty) return
    setDraft(loaded.values)
    setBoxed(numberStates(loaded.values))
    strata.discard()
    fields.set({})
    setClashes({})
    // 22 E.3, brief 49: the picker goes back to what is saved: the kept
    // value, the typed filter gone. Brief 51 (51.5): the pending removal of
    // the held source goes with the other edits.
    setFileTouched(false)
    setOtherRemoved(false)
    setPickErrors({})
    setPickStatus('')
    setPickAlert(null)
    ctl.reset({ text: loaded.values['model'] ?? '' })
    if (
      ctl.folder.state === 'ready' &&
      ctl.folder.rows.some((r) => r.path === savedModel)
    )
      ctl.setPicked(savedModel)
    for (const p of pickers) p.reset()
    setPhase('idle')
    // 56 RO.5: Discard answers the restart offer, as the phase move does.
    offer.discarded()
  }

  // A profile with no form has nothing to save: no Save bar, its Sampling card
  // read-only (MP121.11). An engine that is not installed keeps its own part's
  // fields to read (98.10, MP121.9); the other parts stay editable.
  const noForm = doc.llama === null && doc.strata === null
  const strataFrozen = doc.strata?.available === false
  // D2: the parts are told by their headings where they tell something apart.
  const partsOn = twoEngines || doc.strata !== null
  const barBody = (
    <>
      {/* 16 17d.4a: the restart the save left to make, a row of the bar
              under its buttons, the bar being sticky so the offer stays in
              reach. An edit answers it, as it answers the status line; 56
              RO.5 keeps it across an edit while it is mid-flight, and 56 RO.3
              lets it leave one paragraph once every instance has restarted. */}
      {shadows.length > 0 && doc.name !== null && (
        // 92.10: the reason the Delete waits, out of sight: the Delete
        // describes itself with it (the bar's deleteReasonId) and its words
        // show as the Delete's tip, not as a line of the bar.
        <p id="model-profile-delete-blocked" className="visually-hidden">
          {t('model-profile-delete-blocked')}
        </p>
      )}
      {phase.startsWith('saved') && (
        <NotConvergedBar rows={unfit} nameOf={nameOf} />
      )}
      {!dirty && offer.ids.length > 0 && (
        <RestartOffer
          ids={offer.ids}
          sent={offer.sent}
          nameOf={nameOf}
          renewals={renewals}
          onChanged={onInstances}
          onSent={offer.sentOne}
          onSignIn={(control) => {
            offerControl.current = control
            askSignIn.open()
          }}
        />
      )}
      {canDelete && confirming && (
        <ConfirmDelete
          name={doc.name ?? ''}
          files={<DeleteFilesBlock files={files} />}
          status={deleteStatus || files.readStatus}
          alert={deleteAlert}
          running={deleting}
          onConfirm={() => void doDelete()}
          onCancel={closeConfirm}
          onSignIn={() => setAskingDeleteSignIn(true)}
        />
      )}
      {/* 22 D2.4: the refusal of a delete whose read again took the Delete
              and its group with it: its words go on living in the bar's own
              paragraph (22 D.4, 22 D4.11, 17b review D2). It is no live region
              of the form: it is the answer outliving the control that asked. */}
      {refusal !== null && (
        <p
          id="model-profile-delete-refused"
          role="alert"
          tabIndex={-1}
          className="save-alert"
        >
          {refusal}
        </p>
      )}
    </>
  )
  // 31 A.2: the tags card, open with nothing stored, before Assets. Its field
  // saves each change at once: it is no part of the form. Both forms draw it.
  const tagsCard = (
    <Card
      title={t('model-profile-tags')}
      headingId={cardHeadingId('tags')}
      open={memory.isOpen('tags')}
      onToggle={() => memory.toggle('tags')}
      bodyId={`${cardHeadingId('tags')}-body`}
    >
      <TagsField
        fieldId={tagsId}
        label={t('model-profile-tags-own')}
        hint={t('model-profile-tags-hint')}
        own={tagsOf(doc.tags)}
        write={(tags) => writeModelTags(doc.id, tags)}
        shownText={(tag) => t('model-profile-tag-shown', tag)}
        refusalText={modelTagRefusalText}
        renewals={renewals}
        onSignIn={() => askTags.open()}
        onTimeout={readTags}
        onDirty={tagsDirty}
        suggest={{ read: () => store.read() }}
      />
    </Card>
  )
  // What both card lists take (the Every engine part's and the llama.cpp part's).
  const cardsPage = {
    values: draft,
    loaded: gateValues,
    onEdit: edit,
    boxed,
    onTick: tickBoxed,
    onBoxText: textBoxed,
    errors: fields.errors,
    cards: memory,
    changes: { ...changes, ...boxChanges },
    elsewhere: { fresh: clashes, onUse: useElsewhere },
    ngram: { on: ngramOn, tick: tickNgram, unknown: unknownHeld },
  }
  const archNotice = (
    // Brief 116 (CL116.3, CL116.4): always mounted, so the notice is announced
    // once when a read turns it on.
    <div role="status">
      {archUnknown !== null && (
        <div className="notice">
          <div>
            <p>
              <ArchUnknownText arch={archUnknown} />
            </p>
            <p>{t('model-profile-arch-unknown-next')}</p>
          </div>
        </div>
      )}
    </div>
  )
  const part = (
    id: string,
    title: string,
    intro: ReactNode,
    body: ReactNode,
    remove?: ReactNode,
  ) => {
    const heading = <h2 id={`${fid}-part-${id}`}>{title}</h2>
    return (
      // The same elements whether or not the parts are drawn, so a late answer of
      // the engines' list remounts nothing (MP121.10b).
      <section
        aria-labelledby={partsOn ? `${fid}-part-${id}` : undefined}
        data-bare={partsOn ? undefined : ''}
      >
        {partsOn &&
          (remove === undefined ? (
            heading
          ) : (
            <div data-row="part">
              {heading}
              {remove}
            </div>
          ))}
        {partsOn && intro}
        {body}
      </section>
    )
  }
  // D4: only a profile with two forms offers to remove one.
  const bothForms = doc.llama !== null && doc.strata !== null
  /** Why a form cannot be removed; in use is said first. */
  function removeReason(engine: string): string | null {
    const users = shadows
      .filter((one) => one.engine === engine)
      .map(
        (one) =>
          one.profileName ||
          (names.nameOf('instance', one.profile) ?? t('name-unread')),
      )
    if (users.length > 0)
      return t(
        'model-profile-remove-form-in-use',
        [...new Set(users)].join(', '),
      )
    return dirty ? t('model-profile-remove-form-unsaved') : null
  }
  const removeButtonOf = (engine: string) =>
    bothForms ? (
      <RemoveForm
        engine={engine}
        reason={removeReason(engine)}
        open={removing === engine}
        onPress={() => openRemove(engine)}
      />
    ) : undefined
  const removeConfirmOf = (engine: string) =>
    removing === engine && (
      <RowConfirm
        question={
          engine === LLAMA
            ? t(
                'model-profile-remove-form-question-llama',
                doc.name ?? doc.id,
                engineName(engine),
              )
            : t(
                'model-profile-remove-form-question',
                doc.name ?? doc.id,
                engineName(engine),
              )
        }
        verb={t('model-profile-remove-form-verb')}
        status={removeRunning ? t('confirm-removing') : ''}
        alert={removeAlert}
        running={removeRunning}
        blocked={dirty}
        onConfirm={() => void doRemove()}
        onCancel={closeRemove}
        onSignIn={() => setAskingDeleteSignIn(true)}
      />
    )
  // MP121.12: one chip per form, where the parts are told apart (D2).
  const forms: EngineEntry[] = [
    ...(doc.llama === null
      ? []
      : [{ id: LLAMA, available: doc.llama.available }]),
    ...(doc.strata === null
      ? []
      : [{ id: STRATA, available: doc.strata.available }]),
  ]
  return (
    <>
      {/* MP121.12: the forms of the profile, and the way to add Strata. */}
      {partsOn && forms.length > 0 && (
        <div data-row="engines">
          <span id={`${fid}-engines`}>{t('model-profile-engines')}</span>
          <ChipList labelledBy={`${fid}-engines`}>
            {forms.map((e) => (
              <Chip key={e.id} tag={engineWords(e)} muted={!e.available} />
            ))}
          </ChipList>
          {prepareOffered && (
            <button
              type="button"
              id={prepareButtonId}
              className="secondary icon-button-gap"
              aria-expanded={prepareOpen}
              aria-controls={prepareRegionId}
              onClick={() => {
                if (prepareOpen) closePrepare()
                else setPrepareOpen(true)
              }}
            >
              <Icon name="plus" />
              {t('prepare-open-add')}
            </button>
          )}
        </div>
      )}
      {/* 105.9, 105.10: always in the page, so the Discard's words (and a
          removal's) land in a node that was already there; emptied, not
          unmounted, by a new prepare. */}
      <p role="status" className="save-status">
        {prepStatus.count === prepSignal.count ? prepStatus.text : ''}
      </p>
      {removeUnknown !== null && (
        <p id="model-profile-remove-unknown" role="alert" tabIndex={-1}>
          {removeUnknown}
        </p>
      )}
      {/* Brief 99 (S8d6a): the prepare for Strata, on a node that runs two
          engines (98.11), and the Download panel that shows its progress. */}
      {panel && (
        <DownloadPanel
          only="strata"
          signal={prepSignal}
          onRenewed={onRenewed}
          onReread={onReread}
          onStatus={(text) => setPrepStatus({ text, count: prepSignal.count })}
          rereadRows={onReread}
          hideDoneOf={strataRemoved ? doc.id : undefined}
        />
      )}
      {prepareOffered && (
        <div id={prepareRegionId}>
          {prepareOpen && (
            <StrataPrepare
              key={doc.id}
              profile={doc.id}
              name={doc.name ?? doc.id}
              focusTitle
              savedNote={dirty}
              onCancel={closePrepare}
              onPrepared={(started) => {
                if (started !== null) {
                  setPrepareOpen(false)
                  setStrataRemoved(false)
                }
                offerPrepared(started)
                setPrepSignal((prev) => signalPrepared(prev, started))
              }}
            />
          )}
        </div>
      )}
      {/* Brief 22 IP5.4: the profile has no on/off state, so the state line of
          24 A2.1 is gone with its switch. The Used by section holds the instance
          profiles that list the model (brief 93). */}
      {/* Brief 93 (93.1 to 93.5): the section says where each configuration of
          the model is set. Each configuration links to its entry of the
          instance profile that holds it, and the profile to its page. A model
          no instance profile lists says so and names where to add it. */}
      <section aria-labelledby="model-profile-used-by-title">
        <h2 id="model-profile-used-by-title">
          {t('model-profiles-column-used-by')}
        </h2>
        {shadows.length === 0 && noForm ? (
          // SL123.7: no instance can serve it, so nowhere to send the reader.
          <p className="intro">{t('model-profile-used-by-none')}</p>
        ) : shadows.length === 0 ? (
          <p className="intro">
            {noneBefore}
            <a href="#/profiles/instance">{t('nav-instance-profiles')}</a>
            {noneAfter}
          </p>
        ) : (
          <>
            <p className="intro">{t('model-profile-used-by-intro')}</p>
            <table
              className="used-by"
              aria-labelledby="model-profile-used-by-title"
            >
              <thead>
                <tr>
                  <th scope="col">
                    {t('instance-profile-models-column-name')}
                  </th>
                  <th scope="col">
                    {t('model-profile-used-by-column-profile')}
                  </th>
                </tr>
              </thead>
              <tbody>
                {shadows.map((one) => {
                  const profile =
                    one.profileName ||
                    (names.nameOf('instance', one.profile) ?? t('name-unread'))
                  return (
                    <tr
                      key={one.id}
                      data-enabled={one.enabled === false ? 'false' : 'true'}
                    >
                      <td>
                        <a
                          className="mono"
                          href={instanceProfileModelHref(one.profile, one.id)}
                        >
                          {one.name}
                          {one.enabled === false && (
                            <> {t('instance-profile-model-disabled-tag')}</>
                          )}
                        </a>
                        <span className="used-by-inline muted">
                          {inlineBefore}
                          <a href={instanceProfileHref(one.profile)}>
                            {profile}
                          </a>
                          {inlineAfter}
                        </span>
                      </td>
                      <td>
                        <a href={instanceProfileHref(one.profile)}>{profile}</a>
                      </td>
                    </tr>
                  )
                })}
              </tbody>
            </table>
          </>
        )}
      </section>
      {origin && (
        <dl className="assets">
          {/* Brief 48, CM7d (48.34 to 48.37): the download's origin, read only:
            the repo links its Hugging Face page in a new tab, and the muted
            span names the tag and the first 12 characters of the commit. A
            profile with no origin, or a malformed one, has no row. */}
          <Fragment>
            <dt>{t('model-profile-origin')}</dt>
            <dd>
              <a
                href={hfRepoHref(origin.repo)}
                target="_blank"
                rel="noopener noreferrer"
              >
                {origin.repo}
              </a>{' '}
              <span className="muted">
                {origin.tag === ''
                  ? t(
                      'model-profile-origin-at-commit',
                      origin.commit.slice(0, 12),
                    )
                  : t(
                      'model-profile-origin-at',
                      origin.tag,
                      origin.commit.slice(0, 12),
                    )}
              </span>
            </dd>
          </Fragment>
        </dl>
      )}
      <section>
        {!partsOn && (
          <h2 className="visually-hidden">
            {t('model-profile-settings-title')}
          </h2>
        )}
        {dropped && (
          <p role="alert" className="alert">
            {t('server-edits-dropped')}
          </p>
        )}
        {doc.llama !== null && (
          <>
            {/* 196: the jump list is the page's TOC, between the heading and the
            engine Notice (or the Engine field when there is none), a list of
            buttons that move the focus. H10.1: the list is labelled by its own
            p, which names the nav too (the one text of H10.5, shown as the
            label and as the disclosure's), and below 1280 px the label is
            hidden and the disclosure opens and closes the list. */}
            <nav className="jump" aria-labelledby="model-profile-jump-label">
              <p id="model-profile-jump-label" className="jump-label">
                {t('model-profile-jump-label')}
              </p>
              {/* H10.3: a native button, so Enter and Space come with it. The focus
              it is pressed with is kept: the list it opens and closes holds
              nothing the user needs to be moved to. */}
              <button
                type="button"
                id="model-profile-jump-toggle"
                className="jump-toggle secondary"
                aria-controls="model-profile-jump-list"
                aria-expanded={jumpOpen}
                onClick={(e) => {
                  e.currentTarget.focus()
                  setJumpOpen((open) => !open)
                }}
              >
                {t('model-profile-jump-label')}
                {/* Section 0 of the brief: the chevron follows the text, and the
                stylesheet turns it with the state. */}
                <Icon name="chevron-down" />
              </button>
              {/* H10.1: a closed list carries the class, and the stylesheet hides it
              by that class, never by hidden: the 1280 px rail shows it
              whatever the state is. */}
              <ul
                id="model-profile-jump-list"
                className={jumpOpen ? undefined : 'collapsed'}
              >
                {[
                  { id: cardHeadingId('tags'), title: t('model-profile-tags') },
                  ...cardJumps().slice(0, 1),
                  {
                    id: cardHeadingId('assets'),
                    title: t('model-profile-assets'),
                  },
                  ...cardJumps().slice(1),
                  ...(doc.strata === null ? [] : strata.jumps()),
                ].map(({ id, title }) => (
                  <li key={id}>
                    {/* H9a.1: no class, so .jump ul button owns the look of the
                    index entry and no .secondary declaration is overridden. */}
                    <button type="button" onClick={() => jump(id)}>
                      {title}
                    </button>
                  </li>
                ))}
              </ul>
            </nav>
          </>
        )}
        {noForm && (
          <p className="notice">
            <Icon name="triangle-alert" />
            <span>
              {engineBefore}
              <a href="#/profiles/model">{t('nav-model-profiles')}</a>
              {engineAfter}
            </span>
          </p>
        )}
        <CardControls
          memory={{
            ...memory,
            expandAll: () => {
              memory.expandAll()
              strata.cards.expandAll()
            },
            collapseAll: () => {
              memory.collapseAll()
              strata.cards.collapseAll()
            },
          }}
        />
        {part(
          'shared',
          t('model-profile-part-shared'),
          <p className="intro">{t('model-profile-part-shared-intro')}</p>,
          <>
            {tagsCard}
            <FieldsOff.Provider value={noForm}>
              <ModelProfileCards shared {...cardsPage} />
            </FieldsOff.Provider>
          </>,
        )}
        {doc.llama !== null &&
          part(
            'llama',
            engineName(LLAMA),
            null,
            <>
              {removeConfirmOf(LLAMA)}
              {archNotice}
              {!doc.llama.available && (
                <p className="notice">
                  <Icon name="triangle-alert" />
                  {t('model-profile-engine-unavailable', engineName(LLAMA))}
                </p>
              )}
              <section className="card assets-card">
                {/* H11a.5: a native button, so Enter and Space come with it, and the
              focus it is pressed with stays on it: the body holds nothing
              focusable, so closing strands nothing. */}
                <h3 id={cardHeadingId('assets')} tabIndex={-1}>
                  <button
                    type="button"
                    id="model-profile-assets-toggle"
                    aria-controls="model-profile-assets-body"
                    aria-expanded={memory.isOpen('assets')}
                    onClick={(e) => {
                      e.currentTarget.focus()
                      memory.toggle('assets')
                    }}
                  >
                    <span>{t('model-profile-assets')}</span>
                    <ChangedCount
                      count={
                        (pickerDirty ||
                          anyPickerDirty ||
                          otherPending ||
                          'ple' in changes) &&
                        !memory.isOpen('assets')
                          ? 1
                          : 0
                      }
                    />
                    {/* Section 0 of the brief: the chevron follows the text, and the
                  stylesheet turns it with the state. */}
                    <Icon name="chevron-down" />
                  </button>
                </h3>
                {/* The read-only note of 195 stays outside the body: a closed card
              hides the rows, not the words that say why. */}
                <p className="intro">{t('model-profile-assets-read-only')}</p>
                <div
                  id="model-profile-assets-body"
                  hidden={!memory.isOpen('assets')}
                >
                  <dl className="assets">
                    {assetRows(doc).slice(0, 1).map(AssetItem)}
                  </dl>
                  {/* 22 E.1, brief 49 (49.1): the Model file row is the source
                picker, right after the Engine row; the other rows stay
                read-only. */}
                  {/* 39 DL1.2: the picker's box, marked when changed, holds its
                field, its status line and its alert, and first the notice of
                a held download key or source (49.4, 49.9). */}
                  <div
                    className={
                      pickerChanged ? 'source-picker changed' : 'source-picker'
                    }
                  >
                    {heldNotice !== null && (
                      <p className="notice" id={heldNotice.id}>
                        {heldNotice.text}
                      </p>
                    )}
                    {/* Brief 51 (51.1, 51.2, design choice 1): the Remove of the
                  held source, right after the notice and outside it, on its
                  own line; a pending removal leaves no button (51.3, 51.4). */}
                    {otherSource !== null && !otherPending && (
                      <button
                        type="button"
                        className="secondary"
                        onClick={removeOther}
                      >
                        {t('model-source-other-remove', otherSource[0])}
                      </button>
                    )}
                    {pickerChanged && <ChangedText id={pickId} />}
                    <ModelSourceFields
                      elsewhere={pickElsewhere}
                      ctl={ctl}
                      source="file"
                      noHf
                      errors={pickErrors}
                      fileNote={fileKept ? t('model-file-kept') : undefined}
                      hideCount={fileKept && ctl.folder.state === 'ready'}
                      fileDescribed={
                        [
                          heldNotice?.id,
                          pickerChanged ? `${pickId}-changed` : undefined,
                        ]
                          .filter((one) => one !== undefined)
                          .join(' ') || undefined
                      }
                      onSignIn={() => {
                        signInTo.current = 'folder'
                        askSignIn.open()
                      }}
                    />
                    <p role="status" className="save-status" aria-live="polite">
                      {pickStatus}
                    </p>
                    {pickAlert !== null && (
                      <p role="alert" className="save-alert">
                        {pickAlert.text}
                      </p>
                    )}
                    {pickAlert?.signIn && (
                      <button
                        type="button"
                        id={`${pickIds.hf}-sign-in`}
                        className="secondary"
                        onClick={() => askSignIn.open()}
                      >
                        {t('session-sign-in')}
                      </button>
                    )}
                  </div>
                  {/* 38 F: the projector, then the draft model. */}
                  <OptionalPickerView
                    picker={mm}
                    label={MMPROJ}
                    fileLabel={t('model-profile-mmproj-file')}
                    elsewhere={mmElsewhere}
                    onSignIn={() => {
                      signInTo.current = 'folder'
                      signInFor.current = 'mmproj'
                      askSignIn.open()
                    }}
                    openSignIn={() => askSignIn.open()}
                  />
                  <OptionalPickerView
                    picker={draftPick}
                    label={t('model-profile-draft-model')}
                    fileLabel={t('model-profile-draft-model-file')}
                    fileWords={t('model-profile-model-file')}
                    elsewhere={draftElsewhere}
                    onSignIn={() => {
                      signInTo.current = 'folder'
                      signInFor.current = 'draft'
                      askSignIn.open()
                    }}
                    openSignIn={() => askSignIn.open()}
                  />
                  <PleField
                    off={phase === 'saving'}
                    value={draft['ple'] ?? ''}
                    changed={'ple' in changes}
                    error={fields.errors['ple']}
                    read={ctl}
                    onEdit={(text) => edit('ple', text)}
                  />
                  <dl className="assets">
                    {assetRows(assetDoc).slice(1).map(AssetItem)}
                  </dl>
                </div>
              </section>
              <ModelProfileCards shared={false} {...cardsPage} />
            </>,
            removeButtonOf(LLAMA),
          )}
        {doc.strata !== null &&
          part(
            'strata',
            engineName(STRATA),
            null,
            <FieldsOff.Provider value={strataFrozen}>
              {removeConfirmOf(STRATA)}
              {strataFrozen && (
                <p className="notice">
                  <Icon name="triangle-alert" />
                  {t('model-profile-engine-unavailable', engineName(STRATA))}
                </p>
              )}
              <StrataModelForm form={strata} jumpTargets={doc.llama !== null} />
            </FieldsOff.Provider>,
            removeButtonOf(STRATA),
          )}
        {noForm ? null : (
          <SaveBar
            bar={bar}
            status={status}
            alert={alerts.alert}
            dirty={dirty && !rebasing}
            saving={phase === 'saving'}
            reloadId={reloadId}
            onReload={
              alerts.alert?.action === 'reload' ? askReload.press : undefined
            }
            signInId={signInId}
            onSignIn={
              alerts.alert?.action === 'sign-in' ? askSignIn.open : undefined
            }
            saveId={saveId}
            onDiscard={discard}
            onSave={save}
            deleteId="model-profile-delete"
            deleteLabel={t('model-profile-delete')}
            onDelete={openDelete}
            deleteDisabled={!canDelete}
            deleteExpanded={confirming}
            deleteHint={
              doc.name === null
                ? t('names-failed')
                : shadows.length > 0
                  ? t('model-profile-delete-blocked')
                  : (modelProfileInUseReason(doc.usedBy) ?? undefined)
            }
            deleteReasonId={
              doc.name === null
                ? 'model-profile-names-status'
                : shadows.length > 0
                  ? 'model-profile-delete-blocked'
                  : undefined
            }
            restartNames={offer.pending.map((id) => nameOf(id)).join(', ')}
          >
            {barBody}
          </SaveBar>
        )}
      </section>
      {askReload.asking && (
        <DiscardDialog onKeep={askReload.keep} onDiscard={askReload.confirm} />
      )}
      {askSignIn.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => askSignIn.close()} />
      )}
      {askTags.asking && (
        <SignInDialog
          onSignedIn={tagsSignedIn}
          onClose={() => askTags.close(`${tagsId}-sign-in`)}
        />
      )}
      {/* The sign-in the delete's alert offers (22 D.7): the page and its group
          stay behind it. */}
      {askingDeleteSignIn && (
        <SignInDialog onSignedIn={signedInDelete} onClose={closeDeleteSignIn} />
      )}
    </>
  )
}

/** The Remove button of one form's part (brief 121, MP121.14): switched off
 *  with its reason as the hint when it cannot act. */
function RemoveForm({
  engine,
  reason,
  open,
  onPress,
}: {
  engine: string
  /** Why it cannot act, null when it can (MP121.14). */
  reason: string | null
  open: boolean
  onPress: () => void
}) {
  const id = `model-profile-remove-${engine}`
  const box = useRef<HTMLSpanElement>(null)
  const anchor = useRef<HTMLButtonElement>(null)
  const tip = useRef<HTMLSpanElement>(null)
  const hint = useHint(reason !== null, box)
  return (
    <HintBox boxRef={box} tipRef={tip} hint={hint}>
      <button
        type="button"
        id={id}
        ref={anchor}
        className="secondary icon-button-gap"
        aria-expanded={open}
        aria-disabled={reason === null ? undefined : true}
        aria-describedby={reason === null ? undefined : `${id}-reason`}
        onClick={() => {
          // A tap on a button that cannot act shows its reason (22 D4.18).
          if (reason === null) onPress()
          else hint.show()
        }}
      >
        <Icon name="minus" />
        {t('model-profile-remove-form', engineName(engine))}
      </button>
      {reason !== null && (
        <span id={`${id}-reason`} className="visually-hidden" hidden>
          {reason}
        </span>
      )}
      {reason !== null && hint.shown && (
        <HintTip tipRef={tip} anchorRef={anchor} reason={reason} />
      )}
    </HintBox>
  )
}

/** The confirm in place of the delete (fe/DESIGN.md 5.2, 22 D.2 to 22 D.7, as
 *  16 17b has it on a server profile): the question that names the model
 *  profile, the verb and Cancel, the status line and the alert place. It is
 *  mounted while the delete is asked, so its words and its alert are its own:
 *  closing it clears all of them. */
function ConfirmDelete({
  name,
  files,
  status,
  alert,
  running,
  onConfirm,
  onCancel,
  onSignIn,
}: {
  /** The model profile's name, named in the question (28 V2b.4). */
  name: string
  /** The delete's linked files block (brief 48, CM7c), between the question
   *  and the buttons. */
  files: ReactNode
  status: string
  alert: AlertWords | null
  /** True while the delete runs: both buttons go inactive, Escape is inert. */
  running: boolean
  onConfirm: () => void
  onCancel: () => void
  onSignIn: () => void
}) {
  const uid = useId()
  const questionId = `${uid}-question`

  // The focus moves to Cancel, the verb is one Tab away (22 D.2).
  useEffect(() => {
    document.getElementById('confirm-cancel')?.focus()
  }, [])

  return (
    <div
      role="group"
      className="confirm-group"
      aria-labelledby={questionId}
      onKeyDown={(e) => {
        if (e.key === 'Escape' && !running) onCancel()
      }}
    >
      <p id={questionId}>{t('model-profile-delete-question', name)}</p>
      {files}
      <div className="save-actions">
        <button
          type="button"
          id="confirm-delete"
          className="primary danger"
          aria-disabled={running || undefined}
          onClick={onConfirm}
        >
          {t('confirm-delete')}
        </button>
        <button
          type="button"
          id="confirm-cancel"
          className="secondary"
          aria-disabled={running || undefined}
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
      <p role="status" className="save-status" aria-live="polite">
        {status}
      </p>
      {alert !== null &&
        (alert.profiles === undefined || alert.profiles.length === 0 ? (
          <p role="alert">{alert.text}</p>
        ) : (
          <div role="alert">
            <p>{alert.text}</p>
            <ProfileList profiles={alert.profiles} />
            <p>{t('api-model-profile-file-shared-next')}</p>
          </div>
        ))}
      {alert?.signIn && (
        <button
          type="button"
          id="session-sign-in"
          className="secondary"
          onClick={onSignIn}
        >
          {t('session-sign-in')}
        </button>
      )}
    </div>
  )
}
