// One model's placement entry of one instance profile: `#/profiles/instance/<p>/
// models/<m>`, brief 26, 26.9 to 26.12 (fe/briefs/26-instance-profiles.md). The
// entry is the per-model section of `instance-profiles.ini`: its own read, its
// own save to the entry's route with the revision of the read (the contract's
// IP4), and no Delete (the entry is removed on the profile's page). The cards
// are the model profile page's cards narrowed to the placement keys that moved
// here (`EntryCards.tsx` draws them): the GPUs and Tensor cards read the node's
// device list and the model file's facts, the model profile behind the entry
// lends its `mmproj` and its draft model file to the rules that follow them,
// and the server profile the instance profile names says which GPUs the entry
// may use. This file reads, edits, saves and moves the focus; the mechanics of
// the number, select, checkbox and device fields are the cards' own.
// Every text is in strings/en_US.json.
import {
  Fragment,
  useEffect,
  useId,
  useRef,
  useState,
  type ReactNode,
  type RefObject,
} from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  readModelInfo,
  sessionEnded,
  sessionRevoked,
  type ModelInfoRead,
} from './api.ts'
import ArchUnknownText from './ArchUnknownText.tsx'
import { boxText, tickBox, type Boxed } from './boxed.ts'
import { CardControls, useCardMemory } from './CardControls.tsx'
import { DiscardDialog } from './Dialog.tsx'
import { cardHeadingId } from './ModelProfileCards.tsx'
import EntryCards, {
  cardIds,
  cardJumps,
  cardOf,
  checkRows,
  checkboxDirty,
  checkboxError,
  checkboxSend,
  checkboxState,
  deviceSend,
  deviceState,
  fieldPlace,
  boxedError,
  boxedSend,
  numberStates,
  pageCheckboxRows,
  pageDeviceRows,
  entryFieldRows,
  pageEditableRows,
  pageBoxedRows,
  pageTextRows,
  ruleLocked,
  selectSend,
  selectState,
  textError,
  textSend,
} from './EntryCards.tsx'
import {
  factsRead,
  gpuComposeDevice,
  gpuComposeSplit,
  gpuFileIds,
  gpuFileWeights,
  gpuFacts,
  gpuHas,
  gpuIndexOf,
  gpuLayout,
  gpuNewWeight,
  gpuSplitLoaded,
  gpuWeightFailures,
  readGpuProbe,
  type GpuCardProps,
  type GpuDirection,
  type GpuProbe,
  type ServerGpus,
} from './GpuSplit.tsx'
import { setBlocks, type Layout } from './gpuBlocks.ts'
import {
  applied,
  fieldControl,
  fieldTakesFocus,
  focusFailure,
  focusControl,
  focusField,
  focusMarked,
  gpuBlockNumber,
  type CheckedRow,
} from './formFocus.ts'
import { Icon } from './Icon.tsx'
import { engineName, LLAMA, STRATA, useEngines } from './engines.ts'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { refusalOf, useFieldErrors, type RefusalTable } from './refusal.ts'
import { FieldError, FieldsOff, Hint } from './Field.tsx'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import type { Instance, InstancesStore } from './Instances.tsx'
import { NotConvergedBar } from './NotConverged.tsx'
import { reasonWords, rowsOf, type NotConvergedRow } from './unfit.ts'
import { NamesFailed, statusWithNames } from './NamesFailed.tsx'
import { useNames } from './names.ts'
import { sendFailure } from './save.ts'
import { setEntryEnabled } from './entryEnabled.ts'
import { FAILED, writtenOf } from './InstanceProfilePage.tsx'
import {
  GPU_KEYS,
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
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import type { Session, SignedOut } from './session.ts'
import { CardBox, Loading } from './Skeleton.tsx'
import {
  ADD_ID,
  OT_TEXT,
  otControlId,
  otLayersBad,
  otNewDevice,
  otNewRule,
  otSetLayersText,
  otTensorId,
  rowRule,
  rowsValue,
  tensorRows,
  type TensorCardProps,
  type TensorRow,
} from './TensorPlacement.tsx'
import { CUSTOM as OT_CUSTOM } from './tensorRules.ts'
import { GPU_DEVICES_ID } from './GpuSplit.tsx'
import { shapeFewer, shapeNamed, shapeTakes } from './strataShape.ts'
import StrataEntryCards, {
  STRATA_CARDS,
  strataBoxedOf,
  strataShapeMarks,
  strataCardOf,
  strataChanged,
  strataDropped,
  strataRemoved,
  strataRemovedText,
} from './StrataEntryCards.tsx'
import ModelPick, {
  modelOptions,
  readModelList,
  type PoolModel,
} from './ModelPick.tsx'
import { splitRefused } from './StrataPlacement.tsx'
import { t } from './strings.ts'

/** A configuration's name: the manager's rule for a model profile id (checks::model_profile_id),
 * and the spaces and tabs a name is trimmed of (91.2). */
const NAME_RULE = /^[A-Za-z0-9._-]+$/
const NAME_TRIM = /^[ \t]+|[ \t]+$/g

/** The routes of the reads behind one screen: the entry, the model profile
 * that lends two file paths, and the server profile that names the GPUs. */
const entryPath = (profile: string, model: string): string =>
  `/api/profiles/instance/${encodeURIComponent(profile)}/models/${encodeURIComponent(model)}`
const profilePath = (profile: string): string =>
  `/api/profiles/instance/${encodeURIComponent(profile)}`
const documentPath = (model: string): string =>
  `/api/profiles/model/${encodeURIComponent(model)}/document`
const serverPath = (server: string): string =>
  `/api/profiles/server/${encodeURIComponent(server)}`

/** The entry as the read gives it: the server profile it runs and the
 * placement keys it holds (a key with no value is absent), and the revision a
 * save sends back. */
type EntryDoc = {
  /** The entry's id, the address its saves take (91.6); '' on a reply without one. */
  id: string
  server: string
  revision: string
  values: Record<string, string>
  /** The name clients select this Shadow by (88.19); '' on a reply without one. */
  name: string
  /** The model profile this Shadow is of (88.19); null on a reply without one. */
  shadowOf: { id: string; name: string } | null
  /** The configuration's switch (brief 96): absent in a reply means enabled. */
  enabled: boolean
  /** The engine of the entry's server profile, absent for llama.cpp (98.7). */
  engine: string
  /** False when the engine is no longer installed (98.10). */
  engineAvailable: boolean
}

/** One row of the instance profile's record: a Shadow, with its name (88.6). */
type ModelRow = { id: string; name: string }

/** What the read gave: the entry with what is read beside it, the 404, a
 * failure, the session's answers. */
type Answer =
  | { doc: EntryDoc; beside: Beside }
  | 'missing'
  | 'failed'
  | 'signed-out'
  | 'revoked'

/** The entry a read's body holds, `null` when the body holds none. */
function entryOf(body: unknown): EntryDoc | null {
  if (
    !isRecord(body) ||
    typeof body.server !== 'string' ||
    typeof body.revision !== 'string' ||
    !isRecord(body.values)
  )
    return null
  const values: Record<string, string> = {}
  for (const [key, value] of Object.entries(body.values))
    if (value !== null) values[key] = String(value)
  const shadowOf =
    isRecord(body.shadowOf) && typeof body.shadowOf.id === 'string'
      ? {
          id: body.shadowOf.id,
          name:
            typeof body.shadowOf.name === 'string' ? body.shadowOf.name : '',
        }
      : null
  return {
    id: typeof body.model === 'string' ? body.model : '',
    server: body.server,
    revision: body.revision,
    values,
    name: typeof body.name === 'string' ? body.name : '',
    shadowOf,
    enabled: body.enabled !== false,
    engine: typeof body.engine === 'string' ? body.engine : LLAMA,
    engineAvailable: body.engineAvailable !== false,
  }
}

/** Whether two read values hold the same keys with the same values (96.15). */
function sameValues(a: Record<string, string>, b: Record<string, string>) {
  const keys = Object.keys(a)
  return (
    keys.length === Object.keys(b).length && keys.every((k) => b[k] === a[k])
  )
}

async function readEntry(
  profile: string,
  model: string,
): Promise<
  { doc: EntryDoc } | 'missing' | 'failed' | 'signed-out' | 'revoked'
> {
  try {
    const reply = await call(entryPath(profile, model))
    if (sessionEnded(reply)) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (reply.status === 404) return 'missing'
    const doc = entryOf(reply.body)
    if (!reply.ok || doc === null) return 'failed'
    return { doc }
  } catch {
    return 'failed'
  }
}

/** What the copy's read of the chosen entry answered (86.31, 86.32). */
type CopyRead =
  | { kind: 'doc'; doc: EntryDoc }
  | { kind: 'missing' }
  | { kind: 'signed-out' }
  | { kind: 'revoked' }
  | { kind: 'refused'; key: string }
  | { kind: 'none' }

/** The chosen entry's values, read for the copy (86.31). A refusal names its
 * key when the reply carries one; a read that answered nothing is `none`. */
async function readCopy(profile: string, model: string): Promise<CopyRead> {
  try {
    const reply = await call(entryPath(profile, model))
    if (sessionEnded(reply)) return { kind: 'signed-out' }
    if (sessionRevoked(reply)) return { kind: 'revoked' }
    if (reply.status === 404) return { kind: 'missing' }
    const doc = entryOf(reply.body)
    if (reply.ok && doc !== null) return { kind: 'doc', doc }
    const key = apiError(reply.body)?.key
    return key === undefined ? { kind: 'none' } : { kind: 'refused', key }
  } catch {
    return { kind: 'none' }
  }
}

/** The status line's words of a refused copy (86.32). */
function copyRefusalText(read: CopyRead, name: string): string {
  switch (read.kind) {
    case 'missing':
      return t('api-no-instance-profile-model', name)
    case 'signed-out':
      return t('session-ended-retry')
    case 'revoked':
      return t('session-revoked')
    case 'refused':
      return t('api-other', read.key)
    default:
      return t('request-failed')
  }
}

/** The rows the instance profile lists, in the file's order: `null` when the
 * read answers none (86.28, the control is then not drawn). */
async function readModels(profile: string): Promise<ModelRow[] | null> {
  try {
    const reply = await call(profilePath(profile))
    const body = reply.body
    if (!reply.ok || !isRecord(body) || !Array.isArray(body.models)) return null
    return body.models.flatMap((row) =>
      isRecord(row) && typeof row.id === 'string'
        ? [{ id: row.id, name: typeof row.name === 'string' ? row.name : '' }]
        : [],
    )
  } catch {
    return null
  }
}

/** The reads beside the entry, made once per arrival and in one batch so the
 * form is drawn once, with all of them in: the node's GPUs, the model file's
 * layer facts, the model profile's two file paths and the server profile's GPUs.
 * `null` is a read that answered nothing. */
type Beside = {
  probe: GpuProbe | null
  modelInfo: ModelInfoRead
  fromModel: Record<string, string>
  /** The Strata model's shape, `default` for none; null when its profile could
   * not be read, or the entry is no Strata one (brief 109s). */
  shape: string | null
  devices: ServerGpus
  /** The Strata server profile's build, hip or cuda: its `Backend`, else the
   * only one installed; '' when unknown or not a Strata entry (brief 109). */
  backend: string
  /** The rows the instance profile lists (86e); `null` when unread. */
  models: ModelRow[] | null
  /** The node's model profiles the select offers (128); `null` when unread. */
  list: PoolModel[] | null
}

/** A model profile as the page follows it (CM128.4): its file's facts, the
 * keys of its form the rules follow and, on Strata, its shape. */
type ModelRead = {
  id: string
  modelInfo: ModelInfoRead
  fromModel: Record<string, string>
  shape: string | null
}

/** The keys of the model profile that the entry's rules follow: its model
 * file's companions. Read, shown to those rules and never sent. `hf-repo` and
 * `no-mmproj` decide whether llama.cpp loads the repo's own projector (40 F.7).
 * `spec-type` switches the Draft group on for a drafter of its own, the MTP
 * head (DR1, ModelProfileCards.tsx `specGroupOn`). */
const FROM_MODEL = [
  'mmproj',
  'model-draft',
  'hf-repo-draft',
  'hf-repo',
  'no-mmproj',
  'spec-type',
  'shape',
]

/** The keys of the model profile's form of the entry's engine that the entry's
 * rules follow (`FROM_MODEL`), `null` when it cannot be read: the rules that
 * follow them then read the file as without them, and a Strata entry cannot
 * tell the shape. */
async function readFromModel(
  model: string,
  engine: string,
): Promise<Record<string, string> | 'signed-out' | 'revoked' | null> {
  try {
    const reply = await call(documentPath(model))
    if (sessionEnded(reply)) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    const body = reply.body
    if (!reply.ok || !isRecord(body) || !isRecord(body.forms)) return null
    const form = body.forms[engine]
    if (!isRecord(form) || !isRecord(form.values)) return null
    const values: Record<string, string> = {}
    for (const key of FROM_MODEL) {
      const value = form.values[key]
      if (typeof value === 'string') values[key] = value
    }
    // 40 F.7: a repo model with no `no-mmproj = true` loads the repo's own
    // projector, so the Vision rows read the projector as held.
    if (
      (values.mmproj ?? '') === '' &&
      (values['hf-repo'] ?? '') !== '' &&
      values['no-mmproj'] !== 'true'
    )
      values.mmproj = values['hf-repo']
    return values
  } catch {
    return null
  }
}

/** The model read a pick or a change elsewhere takes (CM128.3): the failure of
 * the profile's own read, else the model with its file's facts, which may be
 * unread. */
async function readModel(
  id: string,
  engine: string,
): Promise<ModelRead | 'failed' | 'signed-out' | 'revoked'> {
  const [form, modelInfo] = await Promise.all([
    readFromModel(id, engine),
    readModelInfo(id, engine),
  ])
  if (form === null) return 'failed'
  if (typeof form === 'string') return form
  return {
    id,
    modelInfo,
    fromModel: form,
    shape: engine === STRATA ? shapeNamed(form.shape) : null,
  }
}

/** What the server profile's `Devices` means for the entry's GPUs (brief 67,
 * B1): the value the file holds, one string (`ROCm0,ROCm1`, or `none` in any
 * case for the CPU) or the list of an earlier answer; `null` and the empty are
 * every GPU, and a read that answered nothing is no answer at all. */
async function readServerDevices(server: string): Promise<ServerGpus> {
  try {
    const reply = await call(serverPath(server))
    const body = reply.body
    if (!reply.ok || !isRecord(body) || !isRecord(body.values))
      return { kind: 'unknown' }
    const devices = body.values.Devices
    const ids = Array.isArray(devices)
      ? devices.map((one) => String(one).trim()).filter((one) => one !== '')
      : typeof devices === 'string'
        ? gpuFileIds(devices)
        : []
    if (ids.length === 0) return { kind: 'all' }
    if (ids.length === 1 && ids[0]!.toLowerCase() === 'none')
      return { kind: 'cpu' }
    return { kind: 'set', ids }
  } catch {
    return { kind: 'unknown' }
  }
}

/** The build a Strata server profile runs (brief 109, SG109 intro). */
async function readStrataBackend(server: string): Promise<string> {
  try {
    const reply = await call(serverPath(server))
    const body = reply.body
    if (!reply.ok || !isRecord(body)) return ''
    const set = isRecord(body.values) ? body.values.Backend : undefined
    if (typeof set === 'string' && set.trim() !== '')
      return set.trim().toLowerCase()
    const builds = Array.isArray(body.backends) ? body.backends : []
    return builds.length === 1 ? String(builds[0]).toLowerCase() : ''
  } catch {
    return ''
  }
}

/** The probe the page's device selects and the GPUs fieldset read (26.10): the
 * node's GPUs the server profile names, in the probe's order. A probe that
 * answered nothing is the profile's own list, with no name and no moment, so
 * the page still offers the GPUs the instance may use. Only a profile that
 * names GPUs (brief 67 B1's `set`) limits the list; `all`, `cpu` and `unknown`
 * leave it whole. Under `cpu` the fieldset lists the entry's own ids alone
 * (brief 67 Part C, point 1), reading this probe for the rows' names. */
function limitedProbe(
  probe: GpuProbe | null | undefined,
  devices: ServerGpus | null | undefined,
): GpuProbe | null | undefined {
  if (probe === undefined) return probe
  if (
    devices === null ||
    devices === undefined ||
    devices.kind !== 'set' ||
    devices.ids.length === 0
  )
    return probe
  const ids = devices.ids
  if (probe === null)
    return {
      devices: ids.map((id) => ({
        id,
        name: null,
        totalMib: null,
        freeMib: null,
      })),
      probedAt: null,
      probeAnswered: false,
      asOfShown: false,
    }
  return {
    ...probe,
    devices: probe.devices.filter((one) => gpuHas(ids, one.id)),
  }
}

/** The entry, then everything the form reads beside it. A read that is not the
 * entry itself leaves nothing else to ask. */
async function readAll(profile: string, model: string): Promise<Answer> {
  const entry = await readEntry(profile, model)
  if (typeof entry === 'string') return entry
  // A Shadow's file, sampling and speculation are its model profile's: the
  // reads that follow ask the original (88.19).
  const original = entry.doc.shadowOf?.id ?? model
  const [probe, modelInfo, modelRead, devices, models, backend, list] =
    await Promise.all([
      readGpuProbe(),
      readModelInfo(original, entry.doc.engine),
      readFromModel(original, entry.doc.engine),
      readServerDevices(entry.doc.server),
      readModels(profile),
      entry.doc.engine === STRATA
        ? readStrataBackend(entry.doc.server)
        : Promise.resolve(''),
      entry.doc.shadowOf === null ? Promise.resolve(null) : readModelList(),
    ])
  const form = typeof modelRead === 'string' ? null : modelRead
  const fromModel = form ?? {}
  return {
    doc: entry.doc,
    beside: {
      probe,
      modelInfo,
      fromModel,
      shape:
        entry.doc.engine === STRATA && form !== null
          ? shapeNamed(form.shape)
          : null,
      devices,
      models,
      backend,
      list,
    },
  }
}

export default function InstanceProfileModelEntry({
  id,
  model,
  nameOf,
  onSignedOut,
  onRenewed,
  onDirty,
  onInstances,
  store,
}: {
  /** The instance profile and the model profile of the address. */
  id: string
  model: string
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the bar's dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
  /** The app's one read of the instance list: a rename asks which instances run
   * the profile (brief 110, RR110.1). */
  store: InstancesStore
}) {
  // The last list the store answered, null while none has (RR110.1).
  const rows = useRef<Instance[] | null>(null)
  useEffect(() => {
    const unwatch = store.watch((a) => {
      if (Array.isArray(a)) rows.current = a
    })
    void store.read()
    return unwatch
  }, [store])
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The names come from the store alone (28 V2b.3): the instance profile's name
  // and the model's. Until the first read answers, and when a name is unread, the
  // kind's heading stands for it, never an id (28 V2b.1, V2b.2).
  const names = useNames()
  const engines = useEngines()
  const profileName = names.nameOf('instance', id)
  // A Shadow's entry carries its own name and its original's (88.19); an entry
  // without them (an older bff) is named from the store, as before.
  const doc = typeof answer === 'object' ? answer.doc : null
  const modelId = doc?.shadowOf?.id ?? model
  const modelUnread =
    names.names !== null &&
    !doc?.name &&
    !doc?.shadowOf?.name &&
    names.nameOf('model', modelId) === null
  const modelName =
    names.names === null
      ? t('instance-profile-entry-heading')
      : (names.nameOf('model', modelId) ?? t('name-unread'))
  const modelShown = doc?.name
    ? doc.name
    : names.names === null ||
        modelUnread ||
        answer === 'missing' ||
        answer === 'failed'
      ? t('instance-profile-entry-heading')
      : modelName
  // The profile's name as the summary and the missing text say it: nothing while
  // the first names read is awaited, name-unread when the read gave none (28 V2b.3).
  const profileText =
    names.names === null ? '' : (profileName ?? t('name-unread'))
  // The line under the h1 says so when a name the entry shows is unread: its
  // model, its instance profile or its server (28 V2b.2). Always mounted.
  const serverUnread =
    typeof answer === 'object' &&
    names.names !== null &&
    answer.doc.server !== '' &&
    names.nameOf('server', answer.doc.server) === null
  const entryUnread =
    names.names !== null &&
    (modelUnread || profileName === null || serverUnread)
  // Raised by the bar's Reload (145): the read starts again.
  const [reads, setReads] = useState(0)
  // A save that took a new name (91.6) addresses the entry by its id from then
  // on, while the route still names it by the name it was opened at. A ref, not
  // state: the rename starts no read, and a read taken later reads by the id.
  const addressed = useRef<{ from: string; id: string } | null>(null)
  // The sign-ins in the bar's dialog (152): `rereads` remounts the form for
  // the new session, `dropped` says the edits went with it, `kept` counts the
  // sign-ins that kept the page (ends the alert).
  const [signIns, setSignIns] = useState({
    rereads: 0,
    dropped: false,
    kept: 0,
  })
  // Whether the form on screen has edits to lose (152).
  const dirty = useRef(false)

  // Read again after a failed read (23 A3): the focus goes to the h1 once it answers.
  const focusOnRead = useRef(false)

  useEffect(() => {
    let live = true
    const entry =
      addressed.current !== null && addressed.current.from === model
        ? addressed.current.id
        : model
    void readAll(id, entry).then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked') {
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
        return
      }
      if (focusOnRead.current) {
        focusOnRead.current = false
        flushSync(() => setAnswer(a))
        focusHeading()
        return
      }
      setAnswer(a)
    })
    return () => {
      live = false
    }
  }, [id, model, onSignedOut, reads])

  function trackDirty(d: boolean) {
    dirty.current = d
    onDirty(d)
  }

  /** Reads the entry again, the edits discarded: the form gives place to the
   * page's loading status until the read lands (145). */
  function reload() {
    setAnswer(undefined)
    setReads((n) => n + 1)
  }

  /** The save took the name `name` (91.6): the page shows it, and the entry is
   * addressed by its id, the hash taking the id form with no history entry. */
  function renamed(name: string) {
    const entry = doc?.id || model
    addressed.current = { from: model, id: entry }
    setAnswer((a) =>
      typeof a === 'object' ? { ...a, doc: { ...a.doc, name } } : a,
    )
    if (entry !== model)
      window.history.replaceState(null, '', instanceProfileModelHref(id, entry))
  }

  /** A sign-in in the bar's dialog (152): the form stays for the same user; for
   * another one its edits are dropped and the entry is read again. */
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

  // The read's entry, once: null while it is awaited or is not an entry.
  const loaded =
    answer !== undefined && typeof answer === 'object' && 'doc' in answer
      ? answer
      : null
  return (
    <>
      <p className="model-profile-back">
        <a href={instanceProfileHref(id)}>
          <Icon name="chevron-left" />
          {profileName
            ? t('instance-profile-entry-back', profileName)
            : t('instance-profile-heading')}
        </a>
      </p>
      <PageHeading text={modelShown} />
      {loaded !== null && engines.showEngine(loaded.doc.engine) && (
        <p className="muted">
          {t('entry-engine', engines.engineName(loaded.doc.engine))}
        </p>
      )}
      {loaded !== null && !loaded.doc.engineAvailable && (
        <p className="notice">
          <Icon name="triangle-alert" />
          {t('entry-engine-unavailable', engineName(loaded.doc.engine))}
        </p>
      )}
      <p role="status">{statusWithNames('', entryUnread, names.reading)}</p>
      <NamesFailed unread={entryUnread} />
      {answer === undefined ||
      answer === 'signed-out' ||
      answer === 'revoked' ? (
        <Loading
          text={t('model-profile-loading')}
          shape={
            <>
              <CardBox />
              <CardBox />
            </>
          }
        />
      ) : answer === 'missing' ? (
        <p>
          {t(
            'instance-profile-entry-missing',
            model,
            profileText === '' ? t('instance-profile-heading') : profileText,
          )}
        </p>
      ) : answer === 'failed' ? (
        <>
          <p>{t('request-failed')}</p>
          <ReadAgain
            onRead={async () => {
              focusOnRead.current = true
              reload()
            }}
          />
        </>
      ) : (
        <Content
          key={signIns.rereads}
          profile={id}
          profileName={profileText}
          model={answer.doc.id || model}
          doc={answer.doc}
          beside={answer.beside}
          dropped={signIns.dropped}
          renewals={signIns.kept}
          nameOf={nameOf}
          onDirty={trackDirty}
          onReload={reload}
          onMissing={() => setAnswer('missing')}
          onRenewed={renewed}
          onRenamed={renamed}
          onInstances={onInstances}
          rows={rows}
        />
      )}
    </>
  )
}

/** The question of a rename that restarts (RR110.2): a Confirm in place under
 * the bar's buttons, Cancel focused on mount, Escape closing it. */
function RenameConfirm({
  name,
  instances,
  onConfirm,
  onCancel,
}: {
  name: string
  instances: string
  onConfirm: () => void
  onCancel: () => void
}) {
  const cancel = useRef<HTMLButtonElement>(null)
  useEffect(() => {
    cancel.current?.focus()
  }, [])
  return (
    <div
      role="group"
      className="confirm-group"
      aria-labelledby="instance-profile-entry-rename-question"
      aria-describedby="instance-profile-entry-rename-effects"
      onKeyDown={(e) => {
        if (e.key === 'Escape') onCancel()
      }}
    >
      <p id="instance-profile-entry-rename-question">
        {t('instance-profile-entry-rename-question', name, instances)}
      </p>
      <p id="instance-profile-entry-rename-effects">
        {t('instance-profile-entry-rename-effects')}
      </p>
      <div className="save-actions">
        <button
          id="instance-profile-entry-rename-confirm"
          type="button"
          className="primary"
          onClick={onConfirm}
        >
          {t('instance-profile-entry-rename-confirm')}
        </button>
        <button
          ref={cancel}
          type="button"
          className="secondary"
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
    </div>
  )
}

/** The summary line of 26.9: the sentence with its two names as links. */
function Summary({
  profile,
  profileName,
  server,
  serverName,
  originalName,
}: {
  profile: string
  /** The profile's name as the sentence says it: '' while no name is read. */
  profileName: string
  server: string
  serverName: string
  /** The original model profile's name, as plain text (88.19). */
  originalName: string
}) {
  // `t` leaves a placeholder it has no value for, so the sentence splits on them.
  const parts = t('instance-profile-entry-summary').split(/(\{0\}|\{1\}|\{2\})/)
  return (
    <p id="instance-profile-entry-summary">
      {parts.map((part, n) => (
        <Fragment key={n}>
          {part === '{0}' ? (
            originalName
          ) : part === '{1}' ? (
            profileName === '' ? null : (
              <a href={instanceProfileHref(profile)}>{profileName}</a>
            )
          ) : part === '{2}' ? (
            serverName === '' ? null : (
              <a href={serverProfileHref(server)}>{serverName}</a>
            )
          ) : (
            part
          )}
        </Fragment>
      ))}
    </p>
  )
}

/** A sentence of the strings file, its {0} replaced by the link it is given. */
function Sentence({ text, link }: { text: string; link: ReactNode }) {
  const [before, after] = text.split('{0}')
  return (
    <>
      {before}
      {link}
      {after}
    </>
  )
}

/** The ids of the copy control (86e) from the form's id base. */
function copyIds(base: string) {
  return {
    button: `${base}-copy-open`,
    panel: `${base}-copy-panel`,
    title: `${base}-copy-title`,
    select: `${base}-copy-from`,
    note: `${base}-copy-note`,
    replace: `${base}-copy-replace`,
  }
}

/** The copy control of 86e (86.29 to 86.35): the button, the panel it opens in
 * place, and the done line that stays after the panel closes. The state is the
 * form's; this draws it and reports the presses. */
function CopyControl({
  base,
  options,
  picked,
  dirty,
  open,
  busy,
  status,
  signIn,
  done,
  onOpen,
  onClose,
  onPick,
  onReplace,
  onSignIn,
}: {
  base: string
  /** One per other entry of the profile, in the file's order. */
  options: { id: string; name: string }[]
  picked: string
  /** The form has unsaved edits: the note says the copy replaces them too. */
  dirty: boolean
  open: boolean
  /** A read runs: Replace is aria-disabled. */
  busy: boolean
  /** The panel's status line. */
  status: string
  /** A 401: the panel offers the sign-in. */
  signIn: boolean
  /** The line the last copy left, read once the panel is closed. */
  done: string
  onOpen: () => void
  onClose: () => void
  onPick: (id: string) => void
  onReplace: () => void
  onSignIn: () => void
}) {
  const ids = copyIds(base)
  const text = t('instance-profile-entry-copy-open')
  // The select takes the focus when the panel opens (86.30).
  useEffect(() => {
    if (open) document.getElementById(ids.select)?.focus()
  }, [open, ids.select])
  return (
    <>
      <p>
        <button
          type="button"
          id={ids.button}
          className="secondary icon-button-gap"
          aria-expanded={open}
          aria-controls={open ? ids.panel : undefined}
          onClick={() => (open ? onClose() : onOpen())}
        >
          <Icon name="copy" />
          {text}
        </button>
      </p>
      <p role="status">{done}</p>
      {open && (
        <div
          id={ids.panel}
          className="confirm-group entry-copy-panel"
          role="group"
          aria-labelledby={ids.title}
          onKeyDown={(e) => {
            if (e.key === 'Escape') onClose()
          }}
        >
          <h3 id={ids.title}>{text}</h3>
          <div className="field">
            <div className="field-label">
              <label htmlFor={ids.select}>
                {t('instance-profile-entry-copy-from')}
              </label>
            </div>
            <div className="field-control">
              <select
                id={ids.select}
                value={picked}
                aria-describedby={ids.note}
                onChange={(e) => onPick(e.currentTarget.value)}
              >
                {options.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
              </select>
              <p id={ids.note}>
                {t('instance-profile-entry-copy-note')}
                {dirty ? ` ${t('instance-profile-entry-copy-dirty')}` : ''}
              </p>
            </div>
          </div>
          <p role="status">{status}</p>
          {signIn && (
            <p>
              <button type="button" className="secondary" onClick={onSignIn}>
                {t('session-sign-in')}
              </button>
            </p>
          )}
          <div className="save-actions">
            <button
              type="button"
              id={ids.replace}
              className="primary"
              aria-disabled={busy || undefined}
              onClick={onReplace}
            >
              {t('instance-profile-entry-copy-button')}
            </button>
            <button
              type="button"
              className="secondary"
              aria-disabled={busy || undefined}
              onClick={onClose}
            >
              {t('create-cancel')}
            </button>
          </div>
        </div>
      )}
    </>
  )
}

/** What a save answered, read by this page. */
type EntryAnswer =
  | {
      kind: 'saved'
      revision: string
      restart: string[]
      unfit: NotConvergedRow[]
    }
  | { kind: 'signed-out' }
  | { kind: 'revoked' }
  | { kind: 'stale' }
  | {
      kind: 'refused'
      text: string
      field?: string
      key: string
      args: string[]
    }
  | { kind: 'failed'; text: string }

/** The check keys an entry save answers: the model profile save's keys and
 * texts for the settings that live here, and the device rule of an instance
 * profile (26.11). One literal t() call per key. */
const REFUSALS: RefusalTable = {
  text: (key, args) => {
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
      case 'moe-cache-below-floor':
        return t('api-moe-cache-below-floor', ...args)
      case 'share-out-of-range':
        return t('api-share-out-of-range', ...args)
      case 'load-on-startup-over-max':
        return t('api-load-on-startup-over-max', ...args)
      case 'load-on-startup-unlimited':
        return t('api-load-on-startup-unlimited', ...args)
      case 'override-no-pattern':
        return t('api-override-no-pattern', ...args)
      case 'override-no-device':
        return t('api-override-no-device', ...args)
      case 'override-tensor-space':
        return t('api-override-tensor-space', ...args)
      case 'override-bad-device':
        return t('api-override-bad-device', ...args)
      case 'device-bad-name':
        return t('api-device-bad-name', ...args)
      case 'tensor-split-format':
        return t('api-tensor-split-format', ...args)
      // The device rule of an instance profile entry: its args are [model,
      // key, device], and the reply's `field` is the key.
      case 'instance-profile-device-outside':
        return t('api-instance-profile-device-outside', ...args)
      // DV1b: the entry save's device bound answers the key with `field` the
      // entry key (its args are [model, holder, key, device], and only
      // `device` is judged at an entry save), so the page names the GPUs
      // fieldset.
      case 'model-profile-device-outside':
        return t('api-model-profile-device-outside', ...args)
      case 'strata-gpu-list':
        return t('api-strata-gpu-list', ...args)
      case 'strata-spec-needs-prefill':
        return t('api-strata-spec-needs-prefill', ...args)
      case 'strata-shape-key':
        return t('api-strata-shape-key', ...args)
      case 'strata-kv-value':
        return t('api-strata-kv-value', ...args)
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
      case 'share-out-of-range':
      case 'device-bad-name':
        return args[0]
      case 'fit-target-format':
        return 'fit-target'
      case 'moe-cache-with-tensor-split':
      case 'moe-cache-below-floor':
        return 'moe-cache-mib'
      case 'load-on-startup-over-max':
      case 'load-on-startup-unlimited':
        return 'load-on-startup'
      case 'tensor-split-format':
        return 'tensor-split'
      case 'instance-profile-device-outside':
        return args[1]
      // DV1b: the reply's `field` is the entry key, and only `device` is
      // judged at an entry save: the page maps the key to the GPUs fieldset.
      case 'model-profile-device-outside':
        return 'device'
      case 'strata-spec-needs-prefill':
        return 'prefill'
      case 'strata-shape-key':
        return args[0]
      case 'strata-kv-value':
        return 'kv'
      // The card owns the key, and the page answers on the rule the args point
      // at (brief 21, 21 T.12).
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

/** Writes the entry (26.11) and reads the answer by key. */
async function sendEntrySave(
  profile: string,
  model: string,
  revision: string,
  values: Record<string, string | null>,
): Promise<EntryAnswer> {
  let reply
  try {
    reply = await call(entryPath(profile, model), {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision, values }),
    })
  } catch (e) {
    // The fe's own 120 s limit of a PUT: the file may have been written.
    return { kind: 'failed', text: sendFailure(e) }
  }
  if (sessionEnded(reply)) return { kind: 'signed-out' }
  if (sessionRevoked(reply)) return { kind: 'revoked' }
  const body = reply.body
  const failed = { kind: 'failed', text: t('request-failed') } as const
  if (reply.ok) {
    if (
      !isRecord(body) ||
      typeof body.revision !== 'string' ||
      !Array.isArray(body.running)
    )
      return failed
    return {
      kind: 'saved',
      revision: body.revision,
      restart: body.running.filter(
        (id): id is string => typeof id === 'string',
      ),
      unfit: rowsOf(body),
    }
  }
  const error = apiError(body)
  if (error === null) return failed
  switch (error.key) {
    case 'stale-revision':
      return { kind: 'stale' }
    case 'client-not-authorized':
      return { kind: 'failed', text: t('api-client-not-authorized') }
    case 'client-unavailable':
      return { kind: 'failed', text: t('api-client-unavailable') }
    case 'client-timeout':
      return { kind: 'failed', text: t('save-timeout') }
    // 91.5: the manager's refusals of the name go under the name field, with
    // the name the save sent.
    case 'profile-name-taken':
      return {
        kind: 'refused',
        text: t(
          'instance-profile-shadow-name-taken',
          values['display-name'] ?? '',
        ),
        field: 'name',
        key: error.key,
        args: [],
      }
    case 'invalid-model-profile-id':
      return {
        kind: 'refused',
        text: t('api-invalid-model-profile-id', values['display-name'] ?? ''),
        field: 'name',
        key: error.key,
        args: [],
      }
    case 'no-instance-profile-model':
      return {
        kind: 'failed',
        text: t('api-no-instance-profile-model', ...error.args),
      }
    case 'no-instance-profile-named':
      return { kind: 'failed', text: t('api-no-instance-profile-named') }
    case 'no-model-profile-named':
      // With a new model sent, the select is where it is answered (CM128.13).
      if (values['same-as'] !== undefined)
        return { kind: 'refused', text: '', key: error.key, args: error.args }
      return {
        kind: 'failed',
        text: t('api-no-model-profile-named', error.args[0] ?? model),
      }
  }
  const refusal = refusalOf(body, REFUSALS)
  if (refusal !== undefined) return { kind: 'refused', ...refusal }
  return reply.status === 422
    ? {
        kind: 'refused',
        text: t('api-other', error.key),
        key: error.key,
        args: error.args,
      }
    : failed
}

/** The refusals that only a new model brings, with their own words and row
 * (CM128.13). */
function modelRefusal(
  key: string,
  args: string[],
  engine: string,
  picked: string,
): { field: string; text: string } | undefined {
  switch (key) {
    case 'no-model-profile-named':
      return {
        field: 'same-as',
        text: t('api-no-model-profile-for-engine', engine),
      }
    case 'strata-model-key-missing':
      return args[0] === 'mmproj'
        ? { field: 'vision', text: t('strata-entry-vision-no-file', picked) }
        : {
            field: 'same-as',
            text: t('api-strata-model-key-missing', ...args),
          }
    case 'strata-expert-profile-save-twice':
      return {
        field: 'same-as',
        text: t('api-strata-expert-profile-save-twice', picked),
      }
    default:
      return undefined
  }
}

/** The number boxes of a page's rows: the llama.cpp rows, and the Strata rows of a
 * Strata entry (98d.2). */
function boxedOf(
  values: Record<string, string>,
  strata: boolean,
): Record<string, Boxed> {
  return strata
    ? { ...numberStates(values), ...strataBoxedOf(values) }
    : numberStates(values)
}

/** A number field left blank is the key cleared (26.11: null for a cleared key),
 * the same as its Default box ticked. */
function blankIsDefault(b: Boxed | undefined): Boxed | undefined {
  return b !== undefined && !b.ticked && b.text.trim() === ''
    ? { ...b, ticked: true }
    : b
}

/** The loaded entry as a form: the placement cards, editable, and the bar that
 * writes the entry (26.10, 26.11). */
function Content({
  profile,
  profileName,
  model,
  doc,
  beside,
  dropped,
  renewals,
  nameOf,
  onDirty,
  onReload,
  onMissing,
  onRenewed,
  onRenamed,
  onInstances,
  rows,
}: {
  profile: string
  /** The instance profile's name, as the sentence says it ('' while none is read). */
  profileName: string
  model: string
  doc: EntryDoc
  beside: Beside
  /** The edits were dropped by a sign-in as another session (152). */
  dropped: boolean
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  nameOf: (id: string) => string
  onDirty: (dirty: boolean) => void
  onReload: () => void
  /** The entry is gone (a write answered 404): the page shows its missing state. */
  onMissing: () => void
  onRenewed: (session: Session) => boolean
  /** A save took the name the page now shows (91.6). */
  onRenamed: (name: string) => void
  onInstances: () => void
  /** The app's instance list as last read (RR110.1). */
  rows: RefObject<Instance[] | null>
}) {
  const fid = useId()
  // A Strata configuration draws its own cards (98d); the save, the name and the
  // copy are the page's.
  const strata = doc.engine === STRATA
  const [loaded, setLoaded] = useState({
    revision: doc.revision,
    values: doc.values,
    name: doc.name,
  })
  const [draft, setDraft] = useState<Record<string, string>>(doc.values)
  // 128: the saved model, the one the select holds and the one the page follows
  // (they differ while a pick is read).
  const [saved, setSaved] = useState<ModelRead & { name: string }>(() => ({
    id: doc.shadowOf?.id ?? model,
    name: doc.shadowOf?.name ?? '',
    modelInfo: beside.modelInfo,
    fromModel: beside.fromModel,
    shape: beside.shape,
  }))
  const [followed, setFollowed] = useState<ModelRead>(saved)
  const [pick, setPick] = useState(saved.id)
  const pickSeq = useRef(0)
  const [list, setList] = useState<PoolModel[] | null>(beside.list)
  // Set once a pick landed, then the edits it was said at: an edit ends it.
  const [heardAt, setHeardAt] = useState<string | true | null>(null)
  // Why the model a save changed does not apply (CM128.12).
  const [modelUnfit, setModelUnfit] = useState<NotConvergedRow[]>([])
  // The box state of the number fields the form edits (156).
  const [boxed, setBoxed] = useState<Record<string, Boxed>>(() =>
    boxedOf(doc.values, strata),
  )
  const [phase, setPhase] = useState<
    | 'idle'
    | 'saving'
    | 'saved'
    | 'saved-restart-ids'
    | 'saved-unfit'
    | 'rebased-clean'
  >('idle')
  // Brief 41: the read again a save that met a change elsewhere makes, and the
  // fields it clashed on (their fresh value, null when gone).
  const [rebasing, setRebasing] = useState(false)
  const [clashes, setClashes] = useState<Record<string, string | null>>({})
  // The instances the last save left needing a restart (26.12), and the ones
  // its offer has already sent (56 RO.1): the context the bar's offer and its
  // sentence read.
  const offer = useRestartOffer()
  // Brief 110: the question a rename asks before it saves (the instances it
  // restarts, and the edits it was asked at), the restarts the offer then sends,
  // and what the bar says of them.
  const [asking, setAsking] = useState<{ ids: string[]; key: string } | null>(
    null,
  )
  const [chain, setChain] = useState<string[]>([])
  const [renameDone, setRenameDone] = useState<{
    name: string
    extras: string[]
    failed: string[] | null
  } | null>(null)
  // RC118.4: the restarts a rename's OK asked for are a write in progress, from
  // the OK until the offer reports the chain over: Save and Discard wait.
  const chainRunning =
    chain.length > 0 && renameDone !== null && renameDone.failed === null
  // The rows the last save left unapplied (30 N2.1): shown while the phase is a
  // saved one, so the next edit or save takes them away (N2.4).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  // 96.14 to 96.16: the configuration's switch, written apart from Save. It
  // shows the state asked at once, its own status line and restart offer, and
  // is not sent while a write of it is out.
  const [on, setOn] = useState(doc.enabled)
  const [switchStatus, setSwitchStatus] = useState('')
  const [switching, setSwitching] = useState(false)
  const switchInFlight = useRef(false)
  const switchOffer = useRestartOffer()
  // Counts the saves started: a re-read the switch began before a save and lands
  // after it is older than what the save left, so it is dropped (96.15).
  const writes = useRef(0)
  const switchId = `${fid}-enabled`
  // The jump list is closed every time the form mounts (H10.2).
  const [jumpOpen, setJumpOpen] = useState(false)
  // 86e: the instance profile's entries (read on arrival, 86.28) and the copy
  // panel: open, the entry picked, its status line, a read running, the done line.
  const [models, setModels] = useState<ModelRow[] | null>(beside.models)
  const [copyPanel, setCopyPanel] = useState({
    open: false,
    pick: '',
    status: '',
    signIn: false,
    busy: false,
    done: '',
  })
  // A Replace press while the chosen entry is read sends nothing (86.31).
  const copying = useRef(false)
  const others = (models ?? []).filter((row) => row.id !== model)
  const picked = others.some((row) => row.id === copyPanel.pick)
    ? copyPanel.pick
    : (others[0]?.id ?? '')
  const fields = useFieldErrors<string>()
  // The name (91.1 to 91.5): the text typed, trimmed for the checks and the send;
  // its error is `fields.errors.name`.
  const [nameDraft, setNameDraft] = useState(doc.name)
  const nameTrimmed = nameDraft.replace(NAME_TRIM, '')
  const nameDirtyNow = nameTrimmed !== loaded.name
  const nameValid = nameTrimmed !== '' && NAME_RULE.test(nameTrimmed)
  // Not drawn while the manager's refusal of the name shows (91.3, 91.5): the
  // typing clears the refusal, and then the warning comes back for a valid name.
  const nameWarning =
    nameDirtyNow && nameValid && fields.errors.name === undefined
      ? t('instance-profile-entry-name-warning', loaded.name, nameTrimmed)
      : undefined
  const nameId = `${fid}-name`
  const nameHintId = `${nameId}-hint`
  const nameWarnId = `${nameId}-warning`
  const nameErrId = `${nameId}-error`
  const nameDescribedBy = [
    nameHintId,
    ...(nameWarning === undefined ? [] : [nameWarnId]),
    ...(fields.errors.name === undefined ? [] : [nameErrId]),
  ]
  const { probe, devices } = beside
  const { modelInfo, fromModel } = followed
  const sameAs = followed.id !== saved.id ? followed.id : undefined
  const reading = pick !== followed.id
  const names = useNames()
  const engines = useEngines()
  // Nothing is named while the first names read is awaited (28 V2a.3).
  // The original's name: the saved model's (88.19), else the store.
  const originalId = saved.id
  // A Shadow whose read gives no name of the original names it by its id, never
  // empty (88.19); any other entry keeps name-unread.
  // While the store is unread a Shadow still names its original by its id.
  const modelName =
    saved.name ||
    (names.names === null
      ? doc.shadowOf
        ? originalId
        : ''
      : (names.nameOf('model', originalId) ??
        (doc.shadowOf ? originalId : t('name-unread'))))
  const nameOfModel = (one: string): string =>
    one === originalId
      ? modelName || one
      : list?.find((m) => m.id === one)?.name ||
        (names.nameOf('model', one) ?? one)
  const pickedName = nameOfModel(followed.id)
  const modelSelectId = `${fid}-model`
  const serverName =
    names.names === null
      ? ''
      : (names.nameOf('server', doc.server) ?? t('name-unread'))
  const gpus = limitedProbe(probe, devices)
  // The GPUs fieldset's rows: the weights, the ids a check or a refusal marked
  // (`null` is every one that shows) and what the last move announced (GD1.9).
  const [weights, setWeights] = useState<Record<string, string>>(() =>
    gpuFileWeights(
      doc.values['tensor-split'] ?? null,
      gpuFileIds(doc.values['device'] ?? null),
    ),
  )
  const [marks, setMarks] = useState<string[] | null>(null)
  const [moved, setMoved] = useState('')
  // The Tensor placement card: the rules of `override-tensor`, one row each,
  // and the text typed into Rules as text (`null` is nothing typed).
  const [otRows, setOtRows] = useState<TensorRow[]>(() =>
    tensorRows(doc.values['override-tensor'] ?? null),
  )
  const [otText, setOtText] = useState<string | null>(null)
  // A second Save while one runs sends nothing (137).
  const saving = useRef(false)
  const bar = useSaveBarPadding()
  const saveId = 'instance-profile-entry-save'
  const signInId = `${fid}-sign-in`
  const askSignIn = useSignInDialog(signInId)
  // The restart offer's button that asked for the sign-in: the dialog gives the
  // focus back to it, not to Save changes.
  const offerControl = useRef<string | null>(null)

  const changes = changed()
  const dirty =
    Object.keys(changes).length > 0 || nameDirtyNow || pick !== saved.id
  // RR110.3: what the question was asked at; an edit makes it describe another
  // value, so it closes without a word (derived in the render, as the others).
  const editKey = JSON.stringify([
    nameDraft,
    draft,
    boxed,
    weights,
    otRows,
    otText,
    pick,
  ])
  if (asking !== null && asking.key !== editKey) setAsking(null)
  if (heardAt === true) setHeardAt(editKey)
  else if (heardAt !== null && heardAt !== editKey) setHeardAt(null)

  // 128: what the picked model says before the save.
  const removed =
    strata && sameAs !== undefined
      ? strataRemoved(
          followed.shape,
          (fromModel.mmproj ?? '') !== '',
          draft,
          boxed,
          loaded.values,
        )
      : []
  const removedKeys = new Set(removed.map(([key]) => key))
  const kept = (
    strata
      ? (['layer-split', 'max-context', 'expert-cache'] as const)
      : ([
          'ctx-size',
          'tensor-split',
          'n-gpu-layers',
          'n-cpu-moe',
          'override-tensor',
        ] as const)
  ).flatMap((key) => {
    const value = loaded.values[key]
    if (
      value === undefined ||
      ['auto', 'all', '0'].includes(value) ||
      key in changes ||
      removedKeys.has(key)
    )
      return []
    if (key === 'override-tensor') return [t('model-profile-tensor-placement')]
    const label =
      key === 'tensor-split'
        ? t('model-profile-gpu-distribution')
        : key === 'layer-split'
          ? t('strata-entry-layer-split')
          : key === 'max-context'
            ? t('strata-entry-context')
            : key === 'expert-cache'
              ? t('strata-entry-expert-cache')
              : (
                  entryFieldRows().find((row) => row.key === key) as {
                    label: string
                  }
                ).label
    return [`${label} ${value}`]
  })
  const savedBlocks = gpuFacts(saved.modelInfo)?.blockCount
  const pickedBlocks = gpuFacts(modelInfo)?.blockCount
  const pickLines: string[] = []
  if (sameAs !== undefined) {
    if (kept.length > 0)
      pickLines.push(
        t(
          'instance-profile-entry-model-kept',
          nameOfModel(originalId),
          pickedName,
          kept.join(', '),
        ),
      )
    if (
      kept.length > 0 &&
      savedBlocks !== undefined &&
      pickedBlocks !== undefined &&
      savedBlocks !== pickedBlocks
    )
      pickLines.push(
        t(
          'instance-profile-entry-model-layers',
          `${pickedBlocks}`,
          `${savedBlocks}`,
        ),
      )
  }
  // After the kept line the picked model is already named (UL131.3).
  const removedText = removed
    .map(([k, v]) => strataRemovedText(k, v))
    .join(', ')
  const loss =
    sameAs === undefined || removed.length === 0
      ? undefined
      : kept.length > 0
        ? t('instance-profile-entry-model-dropped-next', removedText)
        : t('instance-profile-entry-model-dropped', pickedName, removedText)
  const keptName =
    sameAs !== undefined && !nameDirtyNow
      ? t(
          'instance-profile-entry-name-other-model',
          loaded.name,
          pickedName,
          nameOfModel(originalId),
        )
      : undefined
  useDirtyReport(dirty, onDirty)
  useWarnOnLeave(dirty)
  // 80.3's marked-fields condition for the bar's alert: the row fields' marks
  // and the GPUs fieldset's weight marks, the two tables a refusal fills.
  const alerts = useSaveAlert(
    renewals,
    dirty,
    phase === 'saving',
    Object.keys(fields.errors).length > 0 || marks !== null,
  )

  // The bar's Reload asks before dropping the edits, and the focus goes back to
  // the button when the answer is kept (145).
  const reloadId = `${fid}-reload`
  const askReload = useAsk(dirty, onReload, () =>
    document.getElementById(reloadId)?.focus(),
  )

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

  // RR110.5, RR110.6, RR110.8: what the bar says while a rename's restarts go
  // and once they are over.
  const renameText =
    renameDone === null || dirty || rebasing || phase === 'saving'
      ? undefined
      : renameDone.failed === null ||
          (renameDone.failed.length === 0 && renameDone.extras.length === 0)
        ? t('instance-profile-entry-renamed', renameDone.name)
        : renameDone.failed.length > 0
          ? t(
              'instance-profile-entry-rename-not-restarted',
              renameDone.name,
              renameDone.failed.map((id) => nameOf(id)).join(', '),
            )
          : t(
              'save-saved-restart-ids',
              renameDone.extras.map((id) => nameOf(id)).join(', '),
            )

  /** The question's verb (RR110.4): the group closes, the focus goes to Save
   * changes, and the save is sent with the instances it asked about. */
  function confirmRename() {
    if (asking === null) return
    const ids = asking.ids
    flushSync(() => setAsking(null))
    document.getElementById(saveId)?.focus()
    void save(ids)
  }

  /** Cancel or Escape (RR110.3): nothing is sent, the edits stay. */
  function cancelRename() {
    flushSync(() => setAsking(null))
    document.getElementById(saveId)?.focus()
  }

  // 23 K.18: the cards fold, all open on a first arrival, and the last layout
  // is remembered for the page kind; a save keeps it as it is.
  const memory = useCardMemory('instance-profile-entry', cardIds(), [])
  const strataMemory = useCardMemory(
    'instance-profile-entry-strata',
    STRATA_CARDS,
    ['strata-entry-adaptive'],
  )
  /** Opens the card holding a field before the focus goes to it (23 K.6). */
  function reveal(key: string) {
    if (strata) {
      const card = strataCardOf(key)
      if (card !== undefined) strataMemory.open(card)
      return
    }
    const card = cardOf(key)
    if (card !== undefined) memory.open(card)
  }

  /** A jump button goes to the card whose title it carries: the list it was
   * picked from closes first (H10.4), then the card's heading takes the focus.
   * No hash is written. */
  function jump(id: string) {
    const h3 = document.getElementById(id)
    if (h3 === null) return
    flushSync(() => {
      setJumpOpen(false)
      memory.show(id.slice(cardHeadingId('').length))
    })
    h3.focus()
    h3.scrollIntoView?.()
  }

  /** The name typed (91.2): the field's error clears, and the form is dirty. */
  function editName(text: string) {
    setNameDraft(text)
    fields.clear('name')
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** The name's check on the press of Save (91.4): the error its text gets, or
   * none. The manager judges the other names (91.5). */
  function nameMarkOf(): string | undefined {
    if (!nameDirtyNow || nameValid) return undefined
    return nameTrimmed === ''
      ? t('field-error-required')
      : t('api-invalid-model-profile-id', nameTrimmed)
  }

  /** One control picked: the value it now holds, in the draft. The edit answers
   * the refusal that named this field, its own error only. */
  function edit(key: string, value: string) {
    setDraft((d) => ({ ...d, [key]: value }))
    fields.clear(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    // 56 RO.5: the edit answers the restart offer, unless it is mid-flight.
    offer.edited()
  }

  /** A number field's box (156): the tick keeps the text the input held. */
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

  /** What the user typed in a number field. */
  function textBoxed(key: string, text: string) {
    setBoxed((p) => ({ ...p, [key]: { ticked: false, text } }))
    fields.clear(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** The rows the GPUs fieldset shows checked, in the split order: the ids the
   * draft's `device` names (GD1.10). */
  function gpuChecked(): string[] {
    return gpuFileIds(draft['device'] ?? null)
  }

  /** Checking or unchecking a row (GD1.8): a checked row joins at the end of
   * the checked rows at the weight GD2.3 gives it, an unchecked row takes its
   * weight with it. */
  function gpuToggle(id: string) {
    const checked = gpuChecked()
    const on = gpuHas(checked, id)
    edit(
      'device',
      (on
        ? checked.filter((one) => !gpuHas([one], id))
        : [...checked, id]
      ).join(','),
    )
    setWeights((w) => {
      const next = { ...w }
      if (on) delete next[id]
      else next[id] = gpuNewWeight(checked, w)
      return next
    })
    fields.clear('tensor-split')
    setMarks(null)
  }

  /** Move up or Move down (GD1.9): the row swaps with its neighbour among the
   * checked rows, its weight going with it. */
  function gpuMove(id: string, dir: GpuDirection) {
    const checked = gpuChecked()
    const at = gpuIndexOf(checked, id)
    const to = dir === 'up' ? at - 1 : at + 1
    if (at < 0 || to < 0 || to >= checked.length) return
    const next = [...checked]
    next[at] = next[to]!
    next[to] = checked[at]!
    edit('device', next.join(','))
    setMoved(
      t('model-profile-gpu-moved', id, String(to + 1), String(checked.length)),
    )
    fields.clear('tensor-split')
    setMarks(null)
  }

  /** What the user typed in a row's weight (GD2.1). */
  function gpuWeight(id: string, value: string) {
    setWeights((w) => ({ ...w, [id]: value }))
    fields.clear('tensor-split')
    setMarks(null)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** Auto and Even (GD2.4): every checked row's weight emptied, or set to 1. */
  function gpuWeightsAll(value: string) {
    setWeights(Object.fromEntries(gpuChecked().map((id) => [id, value])))
    fields.clear('tensor-split')
    setMarks(null)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** The GPU layers the blocks are cut over (19 G.11): what the field holds,
   * and nothing while its box is ticked. */
  function gpuLayers(): string {
    const b = boxed['n-gpu-layers']
    return b === undefined ? '' : boxText(b)
  }

  /** The layout the blocks are cut over (19 G.4). */
  function gpuBlocksLayout(): Layout | null {
    return gpuLayout(
      modelInfo,
      gpuLayers(),
      draft['split-mode'] ?? null,
      gpuChecked().length,
    )
  }

  /** The weights a slider's drag started from (19 G.6). */
  const blockBase = useRef<Record<string, string> | null>(null)

  /** A row's block count applied (19 G.6 and 19 G.7): the counts of `base` with
   * that row asking `blocks`, written back as the weights of GD2.5. */
  function gpuBlocksSet(
    id: string,
    blocks: number | null,
    base: Record<string, string>,
  ) {
    const lay = gpuBlocksLayout()
    const checked = gpuChecked()
    const at = gpuIndexOf(checked, id)
    if (lay === null || at < 0 || blocks === null) return
    setWeights(
      Object.fromEntries(
        checked.map((one, i) => [
          one,
          `${
            setBlocks(
              checked.map((each) => (base[each] ?? '').trim()),
              at,
              blocks,
              lay,
            )[i]
          }`,
        ]),
      ),
    )
    fields.clear('tensor-split')
    setMarks(null)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** The two keys the GPUs fieldset composes (GD1.10, GD2.5): the checked rows
   * and their weights say both, so neither is ever typed. */
  function gpuChanges(): Record<string, string | null> {
    const checked = gpuChecked()
    const loadedIds = gpuFileIds(loaded.values['device'] ?? null)
    const device = gpuComposeDevice(checked)
    const deviceWas = gpuComposeDevice(loadedIds)
    const values: Record<string, string | null> = {}
    if (device !== deviceWas) values['device'] = device
    const split = gpuComposeSplit(checked, weights)
    const splitWas = gpuSplitLoaded(loaded.values['tensor-split'] ?? null)
    const loadedWeights = gpuFileWeights(
      loaded.values['tensor-split'] ?? null,
      loadedIds,
    )
    const typed =
      checked.map((id) => (weights[id] ?? '').trim()).join(',') !==
      loadedIds.map((id) => (loadedWeights[id] ?? '').trim()).join(',')
    if ((device !== deviceWas || typed) && split !== splitWas)
      values['tensor-split'] = split
    return values
  }

  /** The Tensor card's controls (21 T.6): each one rewrites its own row. The
   * edit clears the field error of the control it was made on. */
  function otEdit(
    id: number,
    field: string,
    change: (row: TensorRow) => TensorRow,
  ) {
    setOtRows((rows) => rows.map((row) => (row.id === id ? change(row) : row)))
    fields.clear(otControlId(field, id))
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
  }

  /** Add rule (21 T.7): appended after the rules, the focus on its Tensor. The
   * rows are committed before the focus: the Tensor of a row that mounts in this
   * commit exists only after it. */
  function otAdd() {
    const id = otRows.reduce((max, row) => Math.max(max, row.id), 0) + 1
    flushSync(() => {
      setOtRows([...otRows, otNewRule(id, otNewDevice(gpus))])
    })
    document.getElementById(otTensorId(id))?.focus()
  }

  /** Remove (21 T.7): the focus goes to the rule that moved up, else to the one
   * before it, else to Add rule. */
  function otRemove(id: number) {
    const at = otRows.findIndex((row) => row.id === id)
    const rows = otRows.filter((row) => row.id !== id)
    flushSync(() => {
      setOtRows(rows)
    })
    const next = rows[at] ?? rows[at - 1]
    document
      .getElementById(next === undefined ? ADD_ID : otTensorId(next.id))
      ?.focus()
  }

  /** The rules as the file wrote them, read and rendered again: the text 21 T.8
   * compares with the rows' `render`. */
  function otLoadedRender(): string | null {
    return rowsValue(tensorRows(loaded.values['override-tensor'] ?? null))
  }

  /** Whether the rules on screen are an edit of the loaded ones (21 T.8). A
   * Layers text the card cannot read is a change too (21 T.11): what the card
   * shows is not in the value, and the Save that answers it has to be pressable. */
  function otChanged() {
    return rowsValue(otRows) !== otLoadedRender() || otRows.some(otLayersBad)
  }

  /** The Rules as text field's text (21 T.10): what is typed in; while nothing
   * is, the value as the file writes it, and `render` of the rows once they are
   * an edit. */
  function otTextShown(): string {
    if (otText !== null) return otText
    const shown = otChanged()
      ? rowsValue(otRows)
      : (loaded.values['override-tensor'] ?? null)
    return shown ?? ''
  }

  /** Enter, or the focus leaving the Rules as text field (21 T.10): the text
   * becomes the rows, with ids no control of the page carries yet. */
  function otApplyText() {
    if (otText === null) return
    const rows = tensorRows(otText)
    setOtText(null)
    const value = (one: TensorRow[]) => rowsValue(one) ?? ''
    if (value(rows) === value(otRows)) return
    let id = otRows.reduce((max, row) => Math.max(max, row.id), 0)
    setOtRows(rows.map((row) => ({ ...row, id: (id += 1) })))
  }

  /** The card's own checks at Save (21 T.11), keyed by the id of the control
   * each failure marks, in the order the rules are on screen. */
  function otChecks(): Partial<Record<string, string>> {
    const found: Partial<Record<string, string>> = {}
    for (const row of otRows) {
      if (otLayersBad(row))
        found[otControlId('layers', row.id)] = t(
          'model-profile-ot-layers-bad',
          row.layersText,
        )
      if (row.kind === OT_CUSTOM) {
        const pattern = row.customText ?? ''
        const bad =
          pattern === ''
            ? t('model-profile-ot-pattern-empty')
            : /[,=]/.test(pattern)
              ? t('model-profile-ot-pattern-separator')
              : null
        if (bad !== null) found[otControlId('pattern', row.id)] = bad
      }
      if (row.device === '')
        found[otControlId('goes-on', row.id)] = t(
          'model-profile-ot-device-missing',
        )
    }
    return found
  }

  /** Where a refusal naming `override-tensor` goes on the card (21 T.12): the
   * pattern and device keys carry the rule's 1-based position in `args[0]`; a
   * position with no row answers on Rules as text. */
  function otRefusal(
    key: string,
    args: string[],
    text: string,
  ): Partial<Record<string, string>> {
    const row = otRows[Number(args[0]) - 1]
    if (row === undefined) return { [OT_TEXT]: text }
    return {
      [key === 'override-bad-device'
        ? otControlId('goes-on', row.id)
        : row.kind === OT_CUSTOM
          ? otControlId('pattern', row.id)
          : otTensorId(row.id)]: text,
    }
  }

  const tensor: TensorCardProps = {
    rows: otRows,
    probe: gpus,
    modelInfo,
    onKind: (id, kind) =>
      otEdit(id, 'tensor', (row) => ({
        ...row,
        kind,
        ...(kind === OT_CUSTOM
          ? { customText: row.customText ?? rowRule(row).pattern }
          : {}),
      })),
    onLayersText: (id, text) =>
      otEdit(id, 'layers', (row) => otSetLayersText(row, text)),
    onPatternText: (id, text) =>
      otEdit(id, 'pattern', (row) => ({ ...row, customText: text })),
    onDevice: (id, device) =>
      otEdit(id, 'goes-on', (row) => ({ ...row, device })),
    onAdd: otAdd,
    onRemove: otRemove,
    text: otTextShown(),
    onText: (text) => {
      setOtText(text)
      fields.clear(OT_TEXT)
      setPhase((p) => (p === 'saving' ? p : 'idle'))
      offer.edited()
    },
    onApply: otApplyText,
    errors: fields.errors,
  }

  /** The GPU distribution card's state, as the cards' table passes it to the
   * GPUs fieldset. */
  const gpu: GpuCardProps = {
    probe: gpus,
    nodeProbe: probe,
    serverGpus: devices,
    modelInfo,
    weights,
    weightIds: marks,
    loadedDevice: loaded.values['device'] ?? null,
    onToggle: gpuToggle,
    onMove: gpuMove,
    layers: gpuLayers(),
    onWeight: gpuWeight,
    onBlock: (id, raw) =>
      gpuBlocksSet(id, gpuBlockNumber(raw), blockBase.current ?? weights),
    onBlockCommit: (id, raw) => gpuBlocksSet(id, gpuBlockNumber(raw), weights),
    onBlockBase: () => {
      blockBase.current = weights
    },
    onBlockRelease: () => {
      blockBase.current = null
    },
    onAuto: () => gpuWeightsAll(''),
    onEven: () => gpuWeightsAll('1'),
    moved,
  }

  /** The changed keys as the body of the save spells them (132, 133, 155 to
   * 157, 166): a number field with its box ticked is a key to remove, and a key
   * the file never had is sent as nothing. */
  function changed(): Record<string, string | null> {
    const values: Record<string, string | null> = {}
    for (const row of pageEditableRows()) {
      const state = selectState(row, draft)
      if (state === selectState(row, loaded.values)) continue
      values[row.key] = selectSend(row, state)
    }
    for (const row of pageCheckboxRows()) {
      // An invalid `fit` is a state of its own (2h.8's 185).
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
      // A text left blank with its box unticked is a change from a key the file
      // lacks (108b): it marks the field and sends the key's removal.
      // The same holds for a row whose ticked box shows words (108e).
      const b =
        row.kind === 'text' || row.words !== undefined
          ? boxed[row.key]
          : blankIsDefault(boxed[row.key])
      if (b === undefined) continue
      if (b.ticked) {
        if (loaded.values[row.key] !== undefined) values[row.key] = null
      } else if (
        b.text !== was[row.key]?.text ||
        was[row.key]?.ticked === true
      ) {
        // A words row left blank is the key's removal.
        values[row.key] =
          row.words !== undefined && b.text.trim() === ''
            ? null
            : boxedSend(row, b)
      }
    }
    for (const row of pageTextRows()) {
      const send = textSend(draft[row.key] ?? '', row.fraction === true)
      if (send === (loaded.values[row.key] ?? null)) continue
      values[row.key] = send
    }
    Object.assign(values, gpuChanges())
    // 21 T.8: the rules of `override-tensor`, sent when the rows no longer render
    // the loaded ones; no rule left is the key's removal.
    if (otChanged()) values['override-tensor'] = rowsValue(otRows)
    if (strata)
      Object.assign(values, strataChanged(draft, boxed, loaded.values))
    return values
  }

  /** What the cards read as the model file's companions (26.10): the entry's
   * draft, and the model profile's two paths beside it. */
  const shownValues = { ...draft, ...fromModel }
  const loadedValues = { ...loaded.values, ...fromModel }

  /** Save changes (26.11). `confirmed` is the instances a rename's question named
   * and the user agreed to restart (brief 110, RR110.4). */
  async function save(confirmed?: string[]) {
    if (saving.current || reading) return
    // The question under the bar holds Save, the page's own rule too.
    if (asking !== null && confirmed === undefined) return
    if (chainRunning) return
    // 157, 166, 185: every enabled number field whose box is unticked, every
    // text field with a text that is not empty, and every editable checkbox
    // holding a value the engine refuses, is checked, changed or not. A field a
    // rule locks right now is checked only when its draft differs from the
    // loaded value. A failure marks its field, tells the bar, and puts the focus
    // on the first failing control. Nothing is sent.
    const locked = (row: CheckedRow) =>
      ruleLocked(row, draft, loadedValues, boxed, factsRead(modelInfo))
    const failures = checkRows()
      .filter((row) => !locked(row) || row.key in changes)
      .map(
        (row) =>
          [
            row,
            row.kind === 'checkbox'
              ? checkboxError(row, draft)
              : row.kind === 'text' && row.box !== true
                ? textError(row, draft[row.key] ?? '')
                : boxedError(row, blankIsDefault(boxed[row.key])),
          ] as const,
      )
      .filter((one): one is [CheckedRow, string] => one[1] !== undefined)
    // GD2.6: when `tensor-split` is changed and composes a vector, every
    // checked row's weight must be a number.
    const incomplete = gpuWeightFailures(gpuChecked(), weights)
    const weightsBad =
      'tensor-split' in changes &&
      gpuComposeSplit(gpuChecked(), weights) !== null &&
      incomplete.length > 0
    // 21 T.11: the Tensor card's own checks, on the rules shown.
    const otMarks = otChecks()
    const nameMark = nameMarkOf()
    // 109 SG109.9: no layer count, a split that is not rising from 2.
    const splitMark =
      strata &&
      // Save removes the row the picked model does not take, whatever it holds.
      !(
        sameAs !== undefined &&
        followed.shape !== null &&
        !shapeTakes(followed.shape, 'layer-split')
      ) &&
      splitRefused(draft.gpu, boxed['layer-split'], gpuFacts(modelInfo))
        ? t('strata-entry-split-rising')
        : undefined
    // SH2c.8: a row the shape's program refuses that holds a value.
    const shapeMarks = strata
      ? strataShapeMarks(followed.shape, boxed, draft.gpu).filter(
          ([key]) => !removedKeys.has(key),
        )
      : []
    if (
      failures.length > 0 ||
      shapeMarks.length > 0 ||
      splitMark !== undefined ||
      weightsBad ||
      Object.keys(otMarks).length > 0 ||
      nameMark !== undefined
    ) {
      const marked: Record<string, string> = Object.fromEntries(
        failures.map(([row, error]) => [row.key, error]),
      )
      if (weightsBad) {
        marked['tensor-split'] = t('model-profile-gpu-weights-incomplete')
        // The device error a refusal left stands beside it.
        const device = fields.errors['device']
        if (device !== undefined) marked['device'] = device
      }
      Object.assign(marked, otMarks)
      if (splitMark !== undefined) marked['layer-split'] = splitMark
      for (const [key, text] of shapeMarks) marked[key] ??= text
      // Rendered first, so the focused control is announced with its error.
      flushSync(() => {
        alerts.setAlert({ text: t('save-invalid') })
        fields.set(
          nameMark === undefined ? marked : { ...marked, name: nameMark },
        )
        setMarks(weightsBad ? incomplete : null)
      })
      const first = failures[0]
      if (nameMark !== undefined) {
        focusControl(document.getElementById(nameId))
      } else if (first === undefined) {
        if (shapeMarks.length > 0 && !weightsBad) {
          reveal(shapeMarks[0]![0])
          focusField(shapeMarks[0]![0])
        } else if (weightsBad) {
          reveal('tensor-split')
          focusField('tensor-split')
        } else if (splitMark !== undefined) {
          reveal('layer-split')
          focusField('layer-split')
        } else {
          // The Tensor card's rules carry the marks left (21 T.11).
          memory.open('tensor')
          focusMarked(marked)
        }
      } else {
        reveal(first[0].key)
        focusFailure(first[0], locked(first[0]))
      }
      return
    }
    if (!dirty) return
    // RR110.1: a changed name asks first when an active instance runs the
    // profile; no list read yet asks nothing.
    if (confirmed === undefined && nameDirtyNow) {
      const running = (rows.current ?? [])
        .filter(
          (row) => row.instanceProfile === profile && row.state === 'active',
        )
        .map((row) => row.id)
      if (running.length > 0) {
        setAsking({ ids: running, key: editKey })
        return
      }
    }
    const asked = confirmed ?? []
    const sent = draft
    const sentBoxed = boxed
    const sentDraft = nameDraft
    // 91.2: the name is sent with the other values only when it differs.
    const sentName = nameDirtyNow ? nameTrimmed : undefined
    // The entry's whole value set: what the read held, with the changes on it. A
    // Strata entry sends its changed rows alone (98d.2).
    const stale = strata ? strataDropped(draft, loaded.values, changes) : {}
    const values: Record<string, string | null> = strata
      ? { ...changes, ...stale }
      : { ...loaded.values, ...changes }
    // CM128.6: Save removes what the picked model does not take.
    for (const key of removedKeys) {
      if (loaded.values[key] === undefined) delete values[key]
      else values[key] = null
    }
    if (sentName !== undefined) values['display-name'] = sentName
    if (sameAs !== undefined) values['same-as'] = sameAs
    const sentModel = followed
    saving.current = true
    writes.current += 1
    setPhase('saving')
    alerts.setAlert(null)
    fields.set({})
    setMarks(null)
    // 56 RO.5: a new save clears the restart offer's context, as the phase
    // move does today; the answer sets a fresh one.
    offer.answer([])
    setChain([])
    setRenameDone(null)
    setModelUnfit([])
    setHeardAt(null)
    const answer = await sendEntrySave(profile, model, loaded.revision, values)
    saving.current = false
    if (answer.kind === 'saved') {
      const next = {
        name: sentName ?? loaded.name,
        revision: answer.revision,
        values: applied(loaded.values, {
          ...changes,
          ...stale,
          ...Object.fromEntries([...removedKeys].map((key) => [key, null])),
        }),
      }
      setLoaded(next)
      if (sameAs !== undefined) setSaved({ ...sentModel, name: pickedName })
      if (sentName !== undefined) {
        setNameDraft((d) => (d === sentDraft ? sentName : d))
        onRenamed(sentName)
      }
      // What was sent is the clean state now. An edit made during the PUT stays
      // on screen, dirty against the new loaded values (01's 33b).
      setDraft((d) => (d === sent ? next.values : d))
      setBoxed((b) => (b === sentBoxed ? boxedOf(next.values, strata) : b))
      setClashes({})
      // RR110.5, RR110.8: the asked instances the answer names restart with the
      // OK; any other the answer names keeps the offer's button.
      // CM128.12: a restart would not serve a new model that does not fit.
      const blocked = sameAs !== undefined && on && !strata ? answer.unfit : []
      const running = answer.restart.filter(
        (id) => !blocked.some((row) => row.instance === id),
      )
      setModelUnfit(blocked)
      const toRestart = asked.filter((id) => running.includes(id))
      const extras = running.filter((id) => !asked.includes(id))
      offer.answer(toRestart.length > 0 ? [...toRestart, ...extras] : running)
      if (toRestart.length > 0 && sentName !== undefined) {
        setChain(toRestart)
        setRenameDone({ name: sentName, extras, failed: null })
      }
      setUnfit(answer.unfit)
      setPhase(
        running.length > 0
          ? 'saved-restart-ids'
          : answer.unfit.length > 0
            ? 'saved-unfit'
            : 'saved',
      )
      return
    }
    setPhase('idle')
    switch (answer.kind) {
      // The session's answers: the bar's alert with Sign in after it, the edits
      // kept (151, 153).
      case 'signed-out':
      case 'revoked':
        alerts.setAlert({
          text: t(
            answer.kind === 'revoked'
              ? 'session-revoked'
              : 'session-ended-retry',
          ),
          action: 'sign-in',
          at: renewals,
        })
        return
      case 'stale':
        await rebase()
        return
      case 'refused': {
        // 91.5: the manager's refusal of the name goes under the name field.
        if (answer.field === 'name') {
          flushSync(() => {
            alerts.setAlert({ text: t('save-invalid') })
            fields.set({ name: answer.text })
          })
          focusControl(document.getElementById(nameId))
          return
        }
        // 21 T.12: `override-tensor` is the Tensor card's key, and the refusal
        // marks the control of the rule it names.
        if (answer.field === 'override-tensor') {
          const marked = otRefusal(answer.key, answer.args, answer.text)
          flushSync(() => fields.set(marked))
          memory.open('tensor')
          focusMarked(marked)
          return
        }
        // CM128.13: a refusal the new model brought goes where the user can
        // answer it, else on the select.
        if (sameAs !== undefined) {
          const own = modelRefusal(
            answer.key,
            answer.args,
            engineName(doc.engine),
            pickedName,
          )
          const target = own?.field ?? answer.field
          const text = own?.text ?? answer.text
          if (
            target !== undefined &&
            (own !== undefined || !fieldTakesFocus(target))
          ) {
            const at =
              target !== 'same-as' && fieldTakesFocus(target)
                ? target
                : 'same-as'
            flushSync(() => {
              alerts.setAlert({ text: t('save-invalid') })
              fields.set({ [at]: text })
            })
            if (at === 'same-as')
              focusControl(document.getElementById(modelSelectId))
            else {
              reveal(at)
              focusField(at)
            }
            return
          }
        }
        // 26.11: a refusal with a field this page renders goes under that
        // field and the bar says nothing; a field whose controls are all
        // disabled is told in the bar with the card it sits on (198a).
        const field =
          answer.field !== undefined && fieldControl(answer.field) !== null
            ? answer.field
            : undefined
        const place = field === undefined ? null : fieldPlace(field)
        const at =
          place === null || field === undefined || fieldTakesFocus(field)
            ? null
            : t('save-refused-at', answer.text, place.label, place.card)
        // Rendered first, so the focused control is announced with its error.
        flushSync(() => {
          alerts.setAlert(
            field === undefined
              ? {
                  text:
                    answer.key === 'strata-shape-key' ||
                    answer.key === 'strata-kv-value'
                      ? answer.text
                      : t('save-refused', answer.text),
                }
              : at === null
                ? null
                : { text: at },
          )
          if (field !== undefined) fields.set({ [field]: answer.text })
        })
        if (field !== undefined) {
          reveal(field)
          focusField(field)
        }
        return
      }
      case 'failed':
        alerts.setAlert({ text: answer.text })
    }
  }

  /** A sign-in in the bar's dialog (152): the dialog closes, the alert goes,
   * focus on Save changes, the edits stay. The restart offer's Sign in is the
   * exception: the focus goes back to the button whose restart was refused. */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    const offer = offerControl.current
    offerControl.current = null
    askSignIn.close(offer ?? saveId)
  }

  /** Discard: the controls back to the loaded state, the field marks and the
   * status cleared, focus untouched (136). */
  function discard() {
    if (saving.current || !dirty || asking !== null || chainRunning) return
    setDraft(loaded.values)
    setNameDraft(loaded.name)
    setBoxed(boxedOf(loaded.values, strata))
    setWeights(
      gpuFileWeights(
        loaded.values['tensor-split'] ?? null,
        gpuFileIds(loaded.values['device'] ?? null),
      ),
    )
    setMarks(null)
    setMoved('')
    setOtRows(tensorRows(loaded.values['override-tensor'] ?? null))
    setOtText(null)
    fields.set({})
    setClashes({})
    setPhase('idle')
    // 56 RO.5: Discard answers the restart offer, as the phase move does.
    offer.discarded()
    pickSeq.current += 1
    setPick(saved.id)
    setFollowed(saved)
    setModelUnfit([])
    setHeardAt(null)
  }

  /** A pick (CM128.3): it shows at once and the page follows it once its reads
   * land; an older read that lands is dropped. */
  async function pickModel(one: string) {
    const seq = ++pickSeq.current
    setPick(one)
    fields.clear('same-as')
    fields.clear('vision')
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
    setModelUnfit([])
    setHeardAt(null)
    if (one === saved.id) {
      setFollowed(saved)
      return
    }
    const read = await readModel(one, doc.engine)
    if (seq !== pickSeq.current) return
    if (typeof read === 'string') {
      // Back to what the select held; the saved model as it is now, since the
      // switch's read may have moved it.
      const held = followed.id === saved.id ? view.current.saved : followed
      setPick(held.id)
      setFollowed(held)
      if (read === 'failed')
        fields.set({
          'same-as': t('instance-profile-entry-model-unread', nameOfModel(one)),
        })
      else
        alerts.setAlert({
          text: t(
            read === 'revoked' ? 'session-revoked' : 'session-ended-retry',
          ),
          action: 'sign-in',
          at: renewals,
        })
      return
    }
    setFollowed(read)
    setHeardAt(true)
  }

  /** Read again of the list alone (CM128.2). */
  async function readList() {
    const next = await readModelList()
    if (next === null) return
    flushSync(() => setList(next))
    document.getElementById(modelSelectId)?.focus()
  }

  // The edits as the last render had them, for a read again that lands after
  // them (brief 41): an edit made while the read runs counts.
  const now = {
    changed,
    loaded,
    nameTyped: nameDirtyNow,
    saved,
    pick,
    followed,
  }
  const view = useRef(now)
  useEffect(() => {
    view.current = now
  })

  /** The form's state from one set of values: what the read held with the
   * edits on it, as Discard builds it from the read (brief 41). */
  function reinit(values: Record<string, string>) {
    setDraft(values)
    setBoxed(boxedOf(values, strata))
    setWeights(
      gpuFileWeights(
        values['tensor-split'] ?? null,
        gpuFileIds(values['device'] ?? null),
      ),
    )
    setMarks(null)
    setMoved('')
    setOtRows(tensorRows(values['override-tensor'] ?? null))
    setOtText(null)
  }

  /** Brief 41 (F1.1 to F1.12): a save met a change elsewhere. The entry is read
   * again, the form keeps its edits on top of the fresh values, and the bar says
   * what happened. Nothing is saved here. */
  async function rebase() {
    saving.current = true
    setRebasing(true)
    const a = await readEntry(profile, model)
    await applyRead(a)
    saving.current = false
    setRebasing(false)
  }

  /** What a read again of the entry brings (brief 41): the failures the bar
   * shows, or the fresh values with the edits kept on top of them. */
  async function applyRead(
    a: Awaited<ReturnType<typeof readEntry>>,
    // Whether a write made while the model was read left this answer older.
    outdated: () => boolean = () => false,
  ) {
    // CM128.14: a model changed elsewhere is read before the page takes it.
    let moved: ModelRead | null = null
    let failure: 'failed' | 'signed-out' | 'revoked' | 'missing' | null = null
    if (typeof a === 'string') failure = a
    else if (
      a.doc.shadowOf !== null &&
      a.doc.shadowOf.id !== view.current.saved.id
    ) {
      const id = a.doc.shadowOf.id
      const read =
        view.current.followed.id === id
          ? view.current.followed
          : await readModel(id, a.doc.engine)
      if (outdated()) return
      if (typeof read === 'string') failure = read
      else moved = read
    }
    if (failure !== null || typeof a === 'string') {
      if (failure === 'signed-out' || failure === 'revoked')
        alerts.setAlert({
          text: t(
            failure === 'revoked' ? 'session-revoked' : 'session-ended-retry',
          ),
          action: 'sign-in',
          at: renewals,
        })
      else if (failure === 'missing')
        alerts.setAlert({ text: t('api-no-instance-profile-model', model) })
      else alerts.setAlert({ text: t('save-rebase-failed'), action: 'reload' })
      return
    }
    const { changed: edits, loaded: base } = view.current
    const mine: Edits = edits()
    const clash = clashesOf(base.values, a.doc.values, mine)
    // A pick stays on top of the fresh model, unless it is that model.
    const picked = view.current.pick !== view.current.saved.id
    const newId = moved?.id ?? view.current.saved.id
    const pickEdit = picked && view.current.pick !== newId
    const modelClash = moved !== null && !(picked && !pickEdit)
    if (modelClash) clash['same-as'] = newId
    // Clean: edits were there and every one now equals the fresh value (F1.9).
    const clean =
      (Object.keys(mine).length > 0 || (picked && !pickEdit)) &&
      !stillEdited(a.doc.values, mine) &&
      !pickEdit &&
      !modelClash
    // The GPUs are one field over `device` and `tensor-split`: one label, two keys.
    const rows = entryFieldRows().flatMap(
      (row): { key: string; label?: string }[] =>
        row.key === 'device' && 'label' in row
          ? [row, { key: 'tensor-split', label: row.label }]
          : [row],
    )
    const labelled = [
      { key: 'same-as', label: t('instance-profile-models-add-label') },
      ...rows,
    ]
    const first = labelled.find((row) => row.key in clash)
    flushSync(() => {
      if (moved !== null && a.doc.shadowOf !== null) {
        setSaved({ ...moved, name: a.doc.shadowOf.name })
        if (!pickEdit) {
          pickSeq.current += 1
          setPick(moved.id)
          setFollowed(moved)
        }
      }
      setLoaded({
        name: a.doc.name,
        revision: a.doc.revision,
        values: a.doc.values,
      })
      // A name typed is kept on top of the fresh one (91.2); an untouched one follows it.
      if (!view.current.nameTyped) setNameDraft(a.doc.name)
      reinit(applyEdits(a.doc.values, mine))
      setClashes(clash)
      fields.set({})
      setPhase(clean ? 'rebased-clean' : 'idle')
      alerts.setAlert(
        clean
          ? null
          : first === undefined
            ? { text: t('save-rebased'), tone: 'note' }
            : {
                text: t('save-rebased-clash', clashLabels(labelled, clash)),
                tone: 'note',
              },
      )
    })
    if (first !== undefined) focusClash(first.key)
  }

  /** Brief 41 (R3): the GPUs take the focus on their first enabled control. */
  function focusClash(key: string) {
    if (key === 'same-as') {
      focusControl(document.getElementById(modelSelectId))
      return
    }
    if (GPU_KEYS.includes(key)) {
      reveal('device')
      document
        .getElementById(GPU_DEVICES_ID)
        ?.querySelector<HTMLElement>(
          'input:not([disabled]), select:not([disabled]), button:not([disabled])',
        )
        ?.focus()
      return
    }
    reveal(key)
    focusField(key)
  }

  /** 87.22: the GPU card's intro link opens the Common card and takes the focus
   * to its first GPU checkbox, or to the GPUs legend when no GPU is listed. */
  function gpuCommon() {
    flushSync(() => reveal('device'))
    const fieldset = document.getElementById(GPU_DEVICES_ID)
    const target =
      fieldset?.querySelector<HTMLElement>('input[data-gpu-box]') ??
      fieldset?.querySelector<HTMLElement>('legend')
    target?.focus()
    target?.scrollIntoView?.({ block: 'center' })
  }

  /** Brief 41 (F1.7, R3): "Use this value" takes the fresh value of a key; the
   * GPUs take back both of their keys; the other edits stay on the form. */
  function useElsewhere(key: string) {
    const gone = GPU_KEYS.includes(key) ? GPU_KEYS : [key]
    const others: Edits = { ...changes }
    for (const one of gone) delete others[one]
    flushSync(() => {
      reinit(applyEdits(loaded.values, others))
      setClashes((c) => {
        const next = { ...c }
        for (const one of gone) delete next[one]
        return next
      })
      fields.clear(key)
    })
    focusClash(key)
  }

  /** A row's name as the copy says it: the row's own, else the model's name in
   * the store (`name-unread` for one with none). A row of the record with no
   * name (an older bff) is the original, named as the store names it. */
  function copyNameOf(row: ModelRow): string {
    return row.name || (names.nameOf('model', row.id) ?? t('name-unread'))
  }

  /** Opens the panel in place (86.30); the done line of a copy goes. */
  function copyOpen() {
    setCopyPanel((c) => ({
      ...c,
      open: true,
      status: '',
      signIn: false,
      done: '',
    }))
  }

  /** Closes the panel and returns the focus to its button (86.30). Nothing
   * closes while a read runs. */
  function copyClose() {
    if (copying.current) return
    setCopyPanel((c) => ({ ...c, open: false, status: '', signIn: false }))
    document.getElementById(copyIds(fid).button)?.focus()
  }

  /** Replace (86.31, 86.32): reads the chosen entry, takes its values whole
   * into the form (unsaved until Save changes), then closes the panel. */
  async function copyReplace() {
    const source = picked
    if (copying.current || source === '') return
    const row = others.find((one) => one.id === source)
    const name = row === undefined ? t('name-unread') : copyNameOf(row)
    // The press holds the focus on Replace, whatever the browser did with the click.
    document.getElementById(copyIds(fid).replace)?.focus()
    copying.current = true
    setCopyPanel((c) => ({
      ...c,
      busy: true,
      signIn: false,
      status: t('instance-profile-entry-copy-reading', name),
    }))
    const read = await readCopy(profile, source)
    copying.current = false
    if (read.kind === 'doc') {
      reinit(read.doc.values)
      setCopyPanel((c) => ({
        ...c,
        open: false,
        busy: false,
        status: '',
        done: t('instance-profile-entry-copy-done', name),
      }))
      document.getElementById(copyIds(fid).button)?.focus()
      return
    }
    setCopyPanel((c) => ({
      ...c,
      busy: false,
      status: copyRefusalText(read, name),
      signIn: read.kind === 'signed-out',
    }))
    // The entry is gone: the profile is read again and its option drops (86.32).
    if (read.kind === 'missing') {
      const list = await readModels(profile)
      setModels(
        (prev) => (list ?? prev)?.filter((row) => row.id !== source) ?? null,
      )
    }
  }

  /** Sign in from the panel (86.32): the dialog gives the focus back to Replace. */
  function copySignIn() {
    offerControl.current = copyIds(fid).replace
    askSignIn.open()
  }

  /** The switch's write (96.15): the state asked shows at once; a refusal puts
   *  back the state the switch showed; an answer reads the entry again, so the
   *  next Save sends the revision it left, and the edits of the form stay. */
  async function toggle(next: boolean) {
    if (switchInFlight.current) return
    switchInFlight.current = true
    const was = on
    const name = loaded.name || modelName
    setSwitching(true)
    setOn(next)
    alerts.setAlert(null)
    switchOffer.answer([])
    setSwitchStatus(
      next
        ? t('instance-profile-model-enabling', name)
        : t('instance-profile-model-disabling', name),
    )
    const result = await setEntryEnabled(profile, model, next).then(
      (reply) =>
        writtenOf(reply, profile, {
          'no-instance-profile-model': {
            words: () => t('api-no-instance-profile-model', model),
            field: '',
            reread: true,
          },
          'instance-profile-model-several': {
            words: () => t('api-instance-profile-model-several'),
            field: '',
          },
        }),
      () => ({ ok: false as const, ...FAILED }),
    )
    if (result.ok) {
      setSwitchStatus(
        next
          ? t('instance-profile-model-enabled-done', name)
          : t('instance-profile-model-disabled-done', name),
      )
      switchOffer.answer(result.running)
      const seen = writes.current
      const read = await readEntry(profile, model)
      // A Save in flight, or one that answered since the read began, owns the
      // revision: this read is older, so it is dropped.
      if (!saving.current && writes.current === seen) {
        if (read === 'missing') onMissing()
        else if (
          typeof read === 'object' &&
          (read.doc.shadowOf?.id ?? view.current.saved.id) ===
            view.current.saved.id &&
          sameValues(read.doc.values, view.current.loaded.values)
        )
          // The same values: only the revision moves, no rebase note and no
          // phase or field change; the switch's own status stays.
          setLoaded((l) => ({ ...l, revision: read.doc.revision }))
        else
          await applyRead(read, () => saving.current || writes.current !== seen)
      }
    } else if (result.reread) {
      onMissing()
    } else {
      setSwitchStatus('')
      setOn(was)
      alerts.setAlert({
        text: result.text,
        action: result.signIn ? 'sign-in' : undefined,
      })
      document.getElementById(switchId)?.focus()
    }
    switchInFlight.current = false
    setSwitching(false)
  }

  // The architecture the installed llama.cpp does not know (122 AR122.1 to .4).
  const archUnknown =
    !strata &&
    modelInfo !== null &&
    'facts' in modelInfo &&
    modelInfo.facts.architectureKnown === false
      ? modelInfo.facts.architecture
      : null

  // A configuration whose engine is not installed keeps its fields to read (98.10).
  const frozen = doc.engineAvailable === false
  return (
    <FieldsOff.Provider value={frozen}>
      <>
        {/* The status slot before the Summary stays empty: the arrival notice of a
          copy is retired (brief 88, 88.18). */}
        <div role="status" />
        {/* 26.9: the summary line names the instance profile and the server
          profile, then the link to the model profile's own page. */}
        <Summary
          profile={profile}
          // While the names are unread each blank falls back to its id.
          profileName={profileName === '' ? profile : profileName}
          server={doc.server}
          serverName={serverName === '' ? doc.server : serverName}
          originalName={modelName === '' ? originalId : modelName}
        />
        {doc.shadowOf !== null && (
          <ModelPick
            selectId={modelSelectId}
            options={modelOptions(list, doc.engine, {
              id: originalId,
              name: modelName || originalId,
            })}
            value={pick}
            hint={[
              t('instance-profile-entry-model-hint'),
              ...(engines.showEngine(doc.engine)
                ? [
                    t(
                      'instance-profile-entry-model-listed',
                      engineName(doc.engine),
                    ),
                  ]
                : []),
            ].join(' ')}
            lines={pickLines}
            loss={loss}
            error={fields.errors['same-as']}
            reading={
              reading
                ? t('instance-profile-entry-copy-reading', nameOfModel(pick))
                : ''
            }
            heard={
              heardAt === null
                ? ''
                : [...pickLines, loss, keptName].filter(Boolean).join(' ')
            }
            unfit={modelUnfit.map((row) =>
              t('unfit-row', nameOf(row.instance), reasonWords(row, nameOf)),
            )}
            disabled={frozen}
            saving={phase === 'saving'}
            listFailed={list === null}
            onPick={(one) => void pickModel(one)}
            onReadList={readList}
          />
        )}
        {archUnknown !== null && (
          <p className="muted">
            <ArchUnknownText arch={archUnknown} />
          </p>
        )}
        {loaded.name !== '' && (
          // 91.1: the name clients select is a field of the form, under the summary.
          <div className="field">
            <div className="field-label">
              <label htmlFor={nameId}>
                {t('instance-profile-shadow-name')}
              </label>
            </div>
            <div className="field-control">
              <input
                id={nameId}
                type="text"
                className="mono name-input"
                disabled={frozen}
                value={nameDraft}
                spellCheck={false}
                autoCapitalize="off"
                autoCorrect="off"
                autoComplete="off"
                readOnly={phase === 'saving'}
                aria-disabled={phase === 'saving' || undefined}
                aria-invalid={
                  fields.errors.name === undefined ? undefined : true
                }
                aria-describedby={[
                  ...nameDescribedBy,
                  ...(keptName === undefined ? [] : [`${nameId}-other`]),
                ].join(' ')}
                onChange={(e) => editName(e.target.value)}
              />
              <Hint
                id={nameHintId}
                text={t('instance-profile-entry-name-hint')}
                open
              />
              {nameWarning !== undefined && (
                <p id={nameWarnId} className="field-hint">
                  {nameWarning}
                </p>
              )}
              {keptName !== undefined && (
                <p id={`${nameId}-other`} className="field-hint">
                  {keptName}
                </p>
              )}
              {fields.errors.name !== undefined && (
                <FieldError id={nameErrId} text={fields.errors.name} />
              )}
            </div>
          </div>
        )}
        {strata && <p>{t('entry-strata-intro')}</p>}
        {strata && followed.shape !== null && shapeFewer(followed.shape) && (
          <p className="field-hint">
            {t('strata-shape-fewer', followed.shape)}
          </p>
        )}
        {strata && followed.shape === null && (
          <p className="field-hint">{t('strata-shape-unknown')}</p>
        )}
        {/* 96.14: the configuration's switch, after the name it selects the
          configuration by, before the split sentence. */}
        {!strata && (
          <div className="field">
            <div className="field-label">
              <label htmlFor={switchId}>
                {t('instance-profile-entry-enabled-label')}
              </label>
            </div>
            <div className="field-control">
              <span className="check">
                <input
                  id={switchId}
                  type="checkbox"
                  role="switch"
                  aria-label={t(
                    'instance-profile-model-enabled-switch',
                    loaded.name || modelName,
                  )}
                  checked={on}
                  aria-disabled={switching || undefined}
                  aria-describedby={`${switchId}-state ${switchId}-hint ${switchId}-note`}
                  onChange={(e) => void toggle(e.target.checked)}
                />
                <span id={`${switchId}-state`} aria-hidden="true">
                  {on
                    ? t('instance-profile-model-enabled-on')
                    : t('instance-profile-model-enabled-off')}
                </span>
              </span>
              <p id={`${switchId}-hint`} className="field-hint">
                {t('instance-profile-model-enabled-hint')}
              </p>
              <p id={`${switchId}-note`} className="field-hint">
                {t('instance-profile-entry-enabled-note')}
              </p>
              <p role="status">{switchStatus}</p>
              {switchOffer.ids.length > 0 && (
                <RestartOffer
                  ids={switchOffer.ids}
                  sent={switchOffer.sent}
                  nameOf={nameOf}
                  renewals={renewals}
                  onChanged={onInstances}
                  onSent={switchOffer.sentOne}
                  onSignIn={(control) => {
                    offerControl.current = control
                    askSignIn.open()
                  }}
                />
              )}
            </div>
          </div>
        )}
        {/* 85.3: the paragraph says what this page sets and what the model
          profile holds, and duplicates the entry from the instance profile.
          Nothing while the first names read is awaited (28 V2a.3). */}
        {!strata && names.names !== null && (
          <p id="instance-profile-entry-split">
            <Sentence
              text={t('instance-profile-entry-split')}
              link={
                modelName === '' ? null : (
                  <a href={modelProfileHref(originalId)}>{modelName}</a>
                )
              }
            />{' '}
            <Sentence
              text={t('instance-profile-entry-duplicate-hint')}
              link={
                profileName === '' ? null : (
                  <a href={instanceProfileHref(profile)}>{profileName}</a>
                )
              }
            />
          </p>
        )}
        <section>
          <h2 className="visually-hidden">
            {t('model-profile-settings-title')}
          </h2>
          {dropped && (
            <p role="alert" className="alert">
              {t('server-edits-dropped')}
            </p>
          )}
          {/* 86.28: the control is drawn only when another entry is listed. */}
          {others.length > 0 && (
            <CopyControl
              base={fid}
              options={others.map((row) => ({
                id: row.id,
                name: copyNameOf(row),
              }))}
              picked={picked}
              dirty={dirty}
              open={copyPanel.open}
              busy={copyPanel.busy}
              status={copyPanel.status}
              signIn={copyPanel.signIn}
              done={copyPanel.done}
              onOpen={copyOpen}
              onClose={copyClose}
              onPick={(id) => setCopyPanel((c) => ({ ...c, pick: id }))}
              onReplace={() => void copyReplace()}
              onSignIn={copySignIn}
            />
          )}
          {/* The jump list of the cards the page draws: a list of buttons that
            move the focus to a card's heading, opened below 1280 px by its
            disclosure (H10). */}
          {!strata && (
            <nav
              className="jump"
              aria-labelledby="instance-profile-entry-jump-label"
            >
              <p id="instance-profile-entry-jump-label" className="jump-label">
                {t('model-profile-jump-label')}
              </p>
              <button
                type="button"
                id="instance-profile-entry-jump-toggle"
                className="jump-toggle secondary"
                aria-controls="instance-profile-entry-jump-list"
                aria-expanded={jumpOpen}
                onClick={(e) => {
                  e.currentTarget.focus()
                  setJumpOpen((open) => !open)
                }}
              >
                {t('model-profile-jump-label')}
                <Icon name="chevron-down" />
              </button>
              <ul
                id="instance-profile-entry-jump-list"
                className={jumpOpen ? undefined : 'collapsed'}
              >
                {cardJumps().map(({ id, title }) => (
                  <li key={title}>
                    <button type="button" onClick={() => jump(id)}>
                      {title}
                    </button>
                  </li>
                ))}
              </ul>
            </nav>
          )}
          {!strata && <CardControls memory={memory} />}
          {strata ? (
            <StrataEntryCards
              values={draft}
              boxed={boxed}
              changes={changes}
              errors={fields.errors}
              projector={
                fromModel.mmproj !== undefined && fromModel.mmproj !== ''
              }
              shape={followed.shape}
              removing={sameAs !== undefined}
              loaded={loaded.values}
              probe={probe}
              backend={beside.backend}
              facts={gpuFacts(modelInfo)}
              modelName={pickedName}
              modelHref={modelProfileHref(followed.id)}
              cards={strataMemory}
              onEdit={edit}
              onTick={tickBoxed}
              onBoxText={textBoxed}
            />
          ) : (
            <EntryCards
              cards={memory}
              changes={changes}
              elsewhere={{ fresh: clashes, onUse: useElsewhere }}
              values={shownValues}
              loaded={loadedValues}
              onEdit={edit}
              boxed={boxed}
              onTick={tickBoxed}
              onBoxText={textBoxed}
              errors={fields.errors}
              gpu={gpu}
              tensor={tensor}
              devicesOf={serverName}
              gpuCommon={gpuCommon}
            />
          )}
          {frozen ? null : (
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
              onSave={() => void save()}
              saveDisabled={asking !== null || chainRunning || reading}
              discardDisabled={asking !== null || chainRunning}
              statusText={renameText}
              restartNames={offer.pending.map((id) => nameOf(id)).join(', ')}
            >
              {/* 26.12: the restart the save left to make, a row of the bar under
              its buttons. An edit answers it, as it answers the status line;
              56 RO.5 keeps it across an edit while it is mid-flight, and 56
              RO.3 lets it leave one paragraph once every instance has
              restarted. */}
              {phase.startsWith('saved') && (
                <NotConvergedBar
                  rows={unfit}
                  nameOf={nameOf}
                  modelChanged={modelUnfit.length > 0}
                />
              )}
              {asking !== null && (
                <RenameConfirm
                  name={nameTrimmed}
                  instances={asking.ids.map((id) => nameOf(id)).join(', ')}
                  onConfirm={confirmRename}
                  onCancel={cancelRename}
                />
              )}
              {(!dirty || chain.length > 0) && offer.ids.length > 0 && (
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
                  chain={chain}
                  onChain={(failed) =>
                    setRenameDone((r) => (r === null ? r : { ...r, failed }))
                  }
                />
              )}
            </SaveBar>
          )}
        </section>
        {askReload.asking && (
          <DiscardDialog
            onKeep={askReload.keep}
            onDiscard={askReload.confirm}
          />
        )}
        {askSignIn.asking && (
          <SignInDialog
            onSignedIn={signedIn}
            onClose={() => askSignIn.close()}
          />
        )}
      </>
    </FieldsOff.Provider>
  )
}
