// The Server form of a server profile (fe/briefs/01-server.md, sections 3 and
// 5, on the profile's own page since fe/briefs/16-server-profiles-and-instances.md
// 16 17a.5): the cards and fields of pai-config's Server tab, in its order,
// each control showing the file's value. Every signed-in session edits it: the
// controls follow their dependencies (5.3) and the save bar checks the values,
// sends them typed (5.4) and shows the answer by its key. The answer is read in
// save.ts, shared with the model profile page; this file keeps the keys of its own
// (section 3) and the tables of its check keys.
import {
  useEffect,
  useId,
  useRef,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import { call, isRecord } from './api.ts'
import { BindLine, type BindInterface, ifaceLine } from './BindChoice.tsx'
import { boxText, tickBox, type Boxed } from './boxed.ts'
import Card from './Card.tsx'
import { CardControls, useCardMemory } from './CardControls.tsx'
import { DiscardDialog } from './Dialog.tsx'
import {
  FieldsOff,
  ChangedText,
  CheckboxField,
  DefaultBoxField,
  fieldClass,
  FieldError,
  GroupField,
  SecretField,
  SelectField,
  TextField,
} from './Field.tsx'
import { type GpuDevice, type GpuProbe, type GpuRead } from './GpuSplit.tsx'
import { useFieldErrors, type RefusalTable } from './refusal.ts'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { NotConvergedBar } from './NotConverged.tsx'
import type { NotConvergedRow } from './unfit.ts'
import { sendFailure, saveAnswer, type SaveAnswer } from './save.ts'
import {
  SaveBar,
  useAsk,
  useDirtyReport,
  useSaveAlert,
  useSaveBarPadding,
  useWarnOnLeave,
} from './SaveBar.tsx'
import type { Session } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { sameFileValues } from './NameEdit.tsx'
import { t } from './strings.ts'

/** Values by INI key name, typed JSON. */
type Keys = Record<string, unknown>

/** The server document of GET /api/profiles/server/{id}, as far as the form reads it. */
export type ServerDoc = {
  revision?: unknown
  /** The profile's name (28 V2b.1): null when it could not be read. */
  name?: string | null
  values: Keys
  defaults: Keys
  limits?: unknown
  /** The node's interfaces: absent on a Strata profile (brief 98b). */
  interfaces?: { value: string; label: string }[]
  /** The Strata builds installed, in the order hip, cuda (brief 98b). */
  backends?: unknown
  /** The keys the bff did not send to this session (2.8). */
  withheld?: unknown
  /** The profile's engine, absent for llama.cpp (brief 98.7). */
  engine?: string
  /** False when the engine is no longer installed (brief 98.10). */
  engineAvailable?: boolean
}

/** Whether the bff withheld the API key from this session (27a). */
export function withholdsKey(doc: ServerDoc): boolean {
  return Array.isArray(doc.withheld) && doc.withheld.includes('OpencodeApiKey')
}

/** The node's interfaces as the Bootstrap interface field shows them (brief
 *  72, the read of brief 66 2.3): the read's state and its list. The page
 *  reads them at arrival, beside the profile (brief 72 1.3). */
export type IfaceRead = {
  read: 'pending' | 'ok' | 'failed'
  list: BindInterface[]
}

/** llama-server's log levels, by number (data, not text). */
const LOG_LEVELS = [
  'OUTPUT:0',
  'ERROR:1',
  'WARN:2',
  'INFO:3',
  'TRACE:4',
  'DEBUG:5',
]

/** What the controls hold, by INI key. */
type Draft = {
  Devices: DevicesDraft
  OpencodeBaseUrl: Boxed
  OpencodeApiKey: Boxed
  Threads: Boxed
  ThreadsBatch: Boxed
  ModelsMax: Boxed
  ModelsMemoryMargin: Boxed
  MoeCacheDirectIo: string
  Webui: boolean
  WebuiMcpProxy: boolean
  LogVerbosity: string
  SaveStateOnShutdown: boolean
  StateDir: string
  RocblasUseHipblaslt: string
  RocmHostMemoryGtt: boolean
  RocprofAttach: boolean
  CudaAllreduce: string
  /** The Bootstrap interface (brief 47): the text when the read gave the key,
   *  `null` when it gave none: the form shows and saves only keys the read
   *  gave, the bff's save dropping a key its field list does not name
   *  (`crates/bff/src/server.rs` `body_to_file`). */
  NcclSocketIfname: string | null
  CudaDisableGraphs: boolean
  AttnRotDisable: boolean
}

type Key = keyof Draft

/** The five cards of the form in page order (23 K.13): the ids the memory of
 * `pai-cards:server-profile` keeps. */
const CARD_IDS = ['network', 'resources', 'advanced', 'snapshots', 'sdk']

/** The card each key sits in, for the focus moves that open it first (K.15). */
const CARD_OF: Record<Key, string> = {
  Devices: 'resources',
  OpencodeBaseUrl: 'network',
  OpencodeApiKey: 'network',
  Threads: 'resources',
  ThreadsBatch: 'resources',
  ModelsMax: 'resources',
  ModelsMemoryMargin: 'resources',
  MoeCacheDirectIo: 'resources',
  Webui: 'advanced',
  WebuiMcpProxy: 'advanced',
  LogVerbosity: 'advanced',
  SaveStateOnShutdown: 'snapshots',
  StateDir: 'snapshots',
  RocblasUseHipblaslt: 'sdk',
  RocmHostMemoryGtt: 'sdk',
  RocprofAttach: 'sdk',
  CudaAllreduce: 'sdk',
  NcclSocketIfname: 'sdk',
  CudaDisableGraphs: 'sdk',
  AttnRotDisable: 'sdk',
}

/** The switch that enables a dependent field (5.3). */
const SWITCH_OF: Partial<Record<Key, Key>> = {
  WebuiMcpProxy: 'Webui',
  StateDir: 'SaveStateOnShutdown',
}

/** The text of a value from the file: a number or a string, else nothing. */
function shown(value: unknown): string {
  return typeof value === 'number' || typeof value === 'string'
    ? String(value)
    : ''
}

function unset(value: unknown): boolean {
  return value === null || value === undefined
}

/** A key with a default box: unset shows the default the API gave. */
function withDefault(value: unknown, fallback: unknown): Boxed {
  const ticked = unset(value)
  return { ticked, text: shown(ticked ? fallback : value) }
}

/** A thread count or the API key: unset (or no key) is ticked, with an empty input. */
function auto(value: unknown): Boxed {
  const ticked = unset(value) || value === ''
  return { ticked, text: ticked ? '' : shown(value) }
}

/** The log level's option: the number clamped to 0..5, unset TRACE:4. */
function logLevel(value: unknown): string {
  if (typeof value !== 'number') return '4'
  return String(Math.min(5, Math.max(0, Math.trunc(value))))
}

/** A select's value: one of `known`, anything else `default`. */
function oneOf(value: unknown, known: string[]): string {
  return typeof value === 'string' && known.includes(value) ? value : 'default'
}

/** The MoE cache direct I/O select: `true` on, `false` off, else (null or no key) default. */
function directIo(value: unknown): string {
  return value === true ? 'on' : value === false ? 'off' : 'default'
}

/** The controls of the values `v`. The address is the instance's (26.14), so
 * the form holds no Port and no Bind to. */
function fromValues(v: Keys, d: Keys): Draft {
  return {
    Devices: devicesDraft(v.Devices),
    OpencodeBaseUrl: withDefault(v.OpencodeBaseUrl, d.OpencodeBaseUrl),
    OpencodeApiKey: auto(v.OpencodeApiKey),
    Threads: auto(v.Threads),
    ThreadsBatch: auto(v.ThreadsBatch),
    ModelsMax: withDefault(v.ModelsMax, d.ModelsMax),
    ModelsMemoryMargin: withDefault(v.ModelsMemoryMargin, d.ModelsMemoryMargin),
    MoeCacheDirectIo: directIo(v.MoeCacheDirectIo),
    Webui: v.Webui == null || v.Webui === true,
    WebuiMcpProxy: v.WebuiMcpProxy === true,
    LogVerbosity: logLevel(v.LogVerbosity),
    SaveStateOnShutdown: v.SaveStateOnShutdown === true,
    StateDir: shown(v.StateDir),
    RocblasUseHipblaslt: oneOf(v.RocblasUseHipblaslt, ['on', 'off']),
    RocmHostMemoryGtt:
      v.RocmHostMemoryGtt == null || v.RocmHostMemoryGtt === true,
    RocprofAttach: v.RocprofAttach === true,
    CudaAllreduce: oneOf(v.CudaAllreduce, ['nccl', 'internal', 'none']),
    NcclSocketIfname: Object.hasOwn(v, 'NcclSocketIfname')
      ? shown(v.NcclSocketIfname)
      : null,
    CudaDisableGraphs: v.CudaDisableGraphs === true,
    AttnRotDisable: v.AttnRotDisable === true,
  }
}

const WHOLE = /^-?\d+$/

/** A number box: unset when ticked, else the integer (the trimmed text when it is none). */
function number(b: Boxed): number | string | null {
  if (b.ticked) return null
  const s = b.text.trim()
  return WHOLE.test(s) ? Number(s) : s
}

/**
 * The Base URL as the GUI saves it (`server_form.rs` `form_to_config`):
 * trimmed, every trailing `/` removed, then a trailing `/v1`, then every
 * trailing `/` again; blank is unset.
 */
function baseUrl(b: Boxed): string | null {
  if (b.ticked) return null
  let s = b.text.trim().replace(/\/+$/, '')
  if (s.endsWith('/v1')) s = s.slice(0, -3)
  s = s.replace(/\/+$/, '')
  return s === '' ? null : s
}

/** A folder: trimmed, blank is unset. */
function folder(text: string): string | null {
  const s = text.trim()
  return s === '' ? null : s
}

/** The folder field's placeholder: the folder of the instance that runs the
 * profile, and a profile no instance runs has none (16 17a.8). */
function folderPlaceholder(fallback: unknown): string {
  return typeof fallback === 'string' && fallback !== ''
    ? t('server-folder-instance-default', fallback)
    : t('server-folder-unused-default')
}

/** The GPUs field as the form holds it: every GPU, no GPU, or the listed ids
 * in the order the value lists them (27 R5.2). */
type DevicesDraft = { mode: 'all' | 'some' | 'none'; ids: string[] }

/** The GPUs of a value: no list (null) is every GPU, `none` in any letter case
 * no GPU, anything else the ids it lists. */
function devicesDraft(value: unknown): DevicesDraft {
  if (typeof value !== 'string') return { mode: 'all', ids: [] }
  if (value.toLowerCase() === 'none') return { mode: 'none', ids: [] }
  const ids = value
    .split(',')
    .map((id) => id.trim())
    .filter((id) => id !== '')
  return ids.length === 0 ? { mode: 'all', ids: [] } : { mode: 'some', ids }
}

/** Whether two GPU fields pick the same GPUs, the order aside. */
function sameChoice(a: DevicesDraft, b: DevicesDraft): boolean {
  if (a.mode !== b.mode) return false
  return (
    a.mode !== 'some' ||
    (a.ids.length === b.ids.length && a.ids.every((id) => b.ids.includes(id)))
  )
}

/** What a save sends for the GPUs (27 R5.6): the value as read while the set is
 * unchanged, else the checked ids in the probe's order with the missing ones last. */
function devicesValue(
  d: DevicesDraft,
  saved: DevicesDraft,
  savedValue: unknown,
  probeIds: string[],
): unknown {
  if (sameChoice(d, saved)) return savedValue
  if (d.mode === 'all') return null
  if (d.mode === 'none') return 'none'
  const listed = probeIds.filter((id) => d.ids.includes(id))
  const missing = d.ids.filter((id) => !probeIds.includes(id))
  return [...listed, ...missing].join(',')
}

/** A GPU's row: its id, name and memory; the name is the id when the probe
 * gave none, and no memory is shown when it gave none. */
function deviceLabel(d: GpuDevice): string {
  const name = d.name ?? d.id
  return d.totalMib === null
    ? t('model-profile-device-option', d.id, name)
    : t('server-devices-row', d.id, name, `${d.totalMib}`)
}

/** A row's text with its id in the GPU list's id style (`gpu-id`, 27 R5.11): the
 * first occurrence of the id in the text. */
function withId(text: string, id: string): ReactNode {
  const [before, ...after] = text.split(id)
  return (
    <>
      {before}
      <span className="gpu-id">{id}</span>
      {after.join(id)}
    </>
  )
}

/** What a save sends (5.4); dirty compares these too. */
function toValues(d: Draft): Keys {
  return {
    OpencodeBaseUrl: baseUrl(d.OpencodeBaseUrl),
    OpencodeApiKey:
      d.OpencodeApiKey.ticked || d.OpencodeApiKey.text.trim() === ''
        ? null
        : d.OpencodeApiKey.text,
    Threads: number(d.Threads),
    ThreadsBatch: number(d.ThreadsBatch),
    ModelsMax: number(d.ModelsMax),
    ModelsMemoryMargin: number(d.ModelsMemoryMargin),
    MoeCacheDirectIo:
      d.MoeCacheDirectIo === 'default' ? null : d.MoeCacheDirectIo === 'on',
    Webui: d.Webui,
    WebuiMcpProxy: d.WebuiMcpProxy,
    LogVerbosity: Number(d.LogVerbosity),
    SaveStateOnShutdown: d.SaveStateOnShutdown,
    StateDir: folder(d.StateDir),
    RocblasUseHipblaslt:
      d.RocblasUseHipblaslt === 'default' ? null : d.RocblasUseHipblaslt,
    RocmHostMemoryGtt: d.RocmHostMemoryGtt,
    RocprofAttach: d.RocprofAttach,
    CudaAllreduce: d.CudaAllreduce === 'default' ? null : d.CudaAllreduce,
    // Brief 47: the key goes out only when the read gave it, a null draft
    // being a read that named no such key.
    ...(d.NcclSocketIfname === null
      ? {}
      : { NcclSocketIfname: folder(d.NcclSocketIfname) }),
    CudaDisableGraphs: d.CudaDisableGraphs,
    AttnRotDisable: d.AttnRotDisable,
  }
}

/** `[min, max]` of a key from the API's limits, or null when it gave none. */
function range(limits: unknown, key: string): [number, number] | null {
  const pair = isRecord(limits) ? limits[key] : undefined
  return Array.isArray(pair) &&
    pair.length === 2 &&
    pair.every((n) => typeof n === 'number')
    ? [pair[0], pair[1]]
    : null
}

/** The error of a number box's text, or undefined when it passes. */
function numberError(b: Boxed, limits: unknown, key: string) {
  const r = range(limits, key)
  if (b.ticked || r === null) return undefined
  const s = b.text.trim()
  const [min, max] = r
  if (WHOLE.test(s) && Number(s) >= min && Number(s) <= max) return undefined
  return max === 2147483647
    ? t('field-error-number-min', String(min))
    : t('field-error-number', String(min), String(max))
}

/** The error of a text that the INI file would cut at `;` or `#`. */
function markersError(text: string, checked: boolean) {
  return checked && /[;#]/.test(text)
    ? t('field-error-comment-markers')
    : undefined
}

/** The one interface name of brief 47: the kernel's character set and its
 *  15-character limit, and NCCL's `^`, `=` and `,` refused; the same rule
 *  stands in pai-core's server check, so the bff and the manager agree. */
const IFNAME = /^(?!\.{1,2}$)[A-Za-z0-9._-]{1,15}$/

/** The error of a Bootstrap interface name outside the rule, or undefined when
 *  it passes: blank is the unset it saves as, and always passes. */
function ifnameError(text: string) {
  const s = text.trim()
  return s !== '' && !IFNAME.test(s) ? t('field-error-nccl-ifname') : undefined
}

/** The client checks of 5.4, failures in DOM order. */
function checks(d: Draft, limits: unknown): [Key, string][] {
  const all: [Key, string | undefined][] = [
    [
      'OpencodeBaseUrl',
      markersError(d.OpencodeBaseUrl.text, !d.OpencodeBaseUrl.ticked),
    ],
    [
      'OpencodeApiKey',
      markersError(d.OpencodeApiKey.text, !d.OpencodeApiKey.ticked),
    ],
    [
      'Devices',
      d.Devices.mode === 'some' && d.Devices.ids.length === 0
        ? t('field-error-devices-pick')
        : undefined,
    ],
    ['Threads', numberError(d.Threads, limits, 'Threads')],
    ['ThreadsBatch', numberError(d.ThreadsBatch, limits, 'ThreadsBatch')],
    ['ModelsMax', numberError(d.ModelsMax, limits, 'ModelsMax')],
    [
      'ModelsMemoryMargin',
      numberError(d.ModelsMemoryMargin, limits, 'ModelsMemoryMargin'),
    ],
    ['StateDir', markersError(d.StateDir, d.SaveStateOnShutdown)],
    [
      'NcclSocketIfname',
      d.NcclSocketIfname === null ? undefined : ifnameError(d.NcclSocketIfname),
    ],
  ]
  return all.filter((c): c is [Key, string] => c[1] !== undefined)
}

/** The check keys of 5.6 this form knows: the text of each, and the field each
 * names when the bff names none. One literal t() call per key. */
const REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'not-whole-number-in-range':
        return t('api-not-whole-number-in-range', ...args)
      case 'comment-markers':
        return t('api-comment-markers', ...args)
      case 'device-bad-name':
        return t('api-device-bad-name', ...args)
      // Brief 25 GT2.4: the manager's refusal of a value that is no bool
      // (checks.rs `bool_value`); the reply names the field.
      case 'not-one-of':
        return t('api-not-one-of', ...args)
      case 'load-on-startup-over-max':
        return t('api-load-on-startup-over-max', ...args)
      case 'load-on-startup-unlimited':
        return t('api-load-on-startup-unlimited', ...args)
      case 'client-address-in-use':
        return t('api-client-address-in-use', ...args)
      case 'client-unresolvable-host':
        return t('api-client-unresolvable-host', ...args)
      case 'bind-all-with-others':
        return t('api-bind-all-with-others', ...args)
      // Brief 47: the refusal of a name outside the interface rule
      // (server_cfg::check); the reply names the field.
      case 'nccl-ifname-bad':
        return t('api-nccl-ifname-bad', ...args)
      default:
        return undefined
    }
  },
  field: (key, args) => {
    switch (key) {
      case 'not-whole-number-in-range':
      case 'comment-markers':
        return args[0]
      case 'load-on-startup-over-max':
      case 'load-on-startup-unlimited':
        return 'ModelsMax'
      case 'device-bad-name':
        return 'Devices'
      case 'client-address-in-use':
        return 'Port'
      case 'client-unresolvable-host':
      case 'bind-all-with-others':
        return 'Hostname'
      case 'nccl-ifname-bad':
        return 'NcclSocketIfname'
      default:
        return undefined
    }
  },
}

/** The keys of this page beside the shared ones of `saveAnswer`. */
export function serverKey(key: string): SaveAnswer | undefined {
  switch (key) {
    case 'server-changed-elsewhere':
      return { kind: 'changed-elsewhere' }
    case 'client-no-instance':
      return { kind: 'failed', text: t('instance-gone') }
    case 'client-no-server-profile':
      return { kind: 'failed', text: t('server-profile-gone') }
    default:
      return undefined
  }
}

async function sendSave(
  id: string,
  revision: unknown,
  values: Keys,
  nameOf: (id: string) => string,
): Promise<SaveAnswer> {
  let reply
  try {
    reply = await call(`/api/profiles/server/${encodeURIComponent(id)}`, {
      method: 'PUT',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify({ revision, values }),
    })
  } catch (e) {
    // A timeout may have written the file (4.8, 47d).
    return { kind: 'failed', text: sendFailure(e) }
  }
  return saveAnswer(
    reply,
    (key, args) => {
      if (key === 'model-profile-over-memory') {
        // R3's refusal of a model profile that no longer fits the GPU memory:
        // the name it carries is a model profile, so no control of this form
        // is marked (16 17a.7).
        return {
          kind: 'refused',
          text: t(
            'api-model-profile-over-memory',
            args[0] ?? '',
            nameOf(args[1] ?? ''),
            ...args.slice(2),
          ),
        }
      }
      return serverKey(key)
    },
    REFUSALS,
  )
}

/**
 * The page's run actions: how many started, and the number (from 1) of the
 * last one that settled, 0 for none.
 */
export type Runs = { started: number; settled: number }

/** The page's Delete, the first button of the Save bar's group (22 D4.10),
 *  with what the bar holds under its buttons (22 D4.11): the page owns the
 *  verb, its reason and its confirm, the bar only places them. */
export type PageDelete = {
  id: string
  label: string
  /** A profile an instance runs keeps the Delete on the bar, switched off
   *  (22 D4.10: never hidden). */
  disabled: boolean
  /** Its confirm is open. */
  expanded: boolean
  /** The reason it cannot act (22 D4.2, D4.14): the bar shows it as a visible
   *  `<p id="${id}-reason">` under its buttons, all the time while the verb is
   *  switched off, and the Delete names it as its description. No tip, no
   *  hidden span. */
  reason: string
  /** The id of the page's own line that says the reason, when it has one (28 V2b.2). */
  reasonId?: string
  onOpen: () => void
  /** The confirm, and the paragraph a refused delete leaves. */
  children?: ReactNode
}

export default function ServerForm({
  id,
  doc,
  renewals,
  renames,
  runs,
  pageDelete,
  onDirty,
  onReload,
  onRenewed,
  nameOf,
  onInstances,
  devices,
  devicesReading,
  onReadDevices,
  ifaces,
  ifacesReading,
  onReadIfaces,
}: {
  id: string
  doc: ServerDoc
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  /** The rename reads the page has taken (28 V2d.6): a new one adopts its
   *  revision when its values are the loaded ones. */
  renames: number
  /** A settled action started after a save-saved-restart ends it (44a). */
  runs: Runs
  /** The page's Delete, in the bar's group (22 D4.10). */
  pageDelete?: PageDelete
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** Reads the file again, the edits discarded. */
  onReload: () => void
  /** A sign-in in the dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
  /** The host's GPU read, from the page; undefined while its first read runs. */
  devices: GpuRead | undefined
  /** Whether a Read again of the GPUs runs. */
  devicesReading: boolean
  /** Reads the GPUs again. */
  onReadDevices: () => void
  /** The node's interfaces, read by the page at arrival (brief 72 1.3). */
  ifaces: IfaceRead
  /** Whether a Read again of the interfaces runs. */
  ifacesReading: boolean
  /** Reads the interfaces again. */
  onReadIfaces: () => void
}) {
  const fid = useId()
  const [loaded, setLoaded] = useState({
    revision: doc.revision,
    values: doc.values,
  })
  const [draft, setDraft] = useState(() => fromValues(doc.values, doc.defaults))
  // A rename's fresh read (28 V2d.6): its revision is adopted only when its
  // values are the ones the form loaded, else the next save keeps today's 409.
  const [renamed, setRenamed] = useState(renames)
  if (renamed !== renames) {
    setRenamed(renames)
    if (sameFileValues(doc.values, loaded.values))
      setLoaded({ revision: doc.revision, values: loaded.values })
  }
  const { errors, set: setErrors, clear: clearError } = useFieldErrors<Key>()
  // Brief 47 NS.9 (fe/DESIGN.md): the Bootstrap interface stays shown once a
  // check or a refusal marked it while the AllReduce select hid it, until the
  // select changes or a save succeeds, never on a keystroke of its own.
  const [ifnameRevealed, setIfnameRevealed] = useState(false)
  const [phase, setPhase] = useState<
    | 'idle'
    | 'saving'
    | 'saved'
    | 'saved-restart'
    | 'saved-restart-ids'
    | 'saved-unfit'
  >('idle')
  // The rows the last save left unapplied (30 N2.1): shown while the phase is
  // saved-unfit, so the next edit or save (the phase moves) takes them away (N2.4).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  // The run actions started when the last save-saved-restart answered.
  const [restartAt, setRestartAt] = useState(0)
  // The instances the last save left needing a restart (26.12), and the ones
  // its offer has already sent (56 RO.1): the context the bar's offer and its
  // sentence read.
  const offer = useRestartOffer()
  // A second Save while one runs sends nothing.
  const saving = useRef(false)
  const bar = useSaveBarPadding()
  // The bar's Sign in, and the dialog it opens (36, 43a).
  const signInId = `${fid}-sign-in`
  const saveId = `${fid}-save`
  const askSignIn = useSignInDialog(signInId)
  // The restart offer's button that asked for the sign-in (17d review D1): the
  // dialog gives the focus back to it, not to Save changes.
  const offerControl = useRef<string | null>(null)
  // The host's GPUs, read by the page (27 R5.4): undefined while the first read
  // runs, null when it answered nothing (a session end is the page's to show).
  const probe: GpuProbe | null | undefined =
    devices === undefined
      ? undefined
      : devices.kind === 'read'
        ? devices.probe
        : null
  const probeIds = probe ? probe.devices.map((one) => one.id) : []
  const savedDevices = devicesDraft(loaded.values.Devices)
  const merged = (d: Draft): Keys => ({
    ...loaded.values,
    ...toValues(d),
    Devices: devicesValue(
      d.Devices,
      savedDevices,
      loaded.values.Devices,
      probeIds,
    ),
  })
  const values = merged(draft)
  const savedDraft = fromValues(loaded.values, doc.defaults)
  const saved = merged(savedDraft)
  const dirty = JSON.stringify(values) !== JSON.stringify(saved)
  // A field is changed when its value differs from the loaded one (17 U17e); a
  // card counts its changed fields, shown on its toggle while it is closed.
  const isChanged = (key: Key) =>
    JSON.stringify(values[key]) !== JSON.stringify(saved[key])
  const changedIn = (card: string) =>
    Object.keys(CARD_OF).filter(
      (key) => CARD_OF[key as Key] === card && isChanged(key as Key),
    ).length

  useDirtyReport(dirty, onDirty)
  useWarnOnLeave(dirty)
  // The bar's alert, with the rule of 2h.4b (198b, 198c, 198g): it knows the
  // form's dirtiness and whether a save is in flight (the flag, not the
  // status: an edit made while the PUT runs leaves the status of the page), so
  // an alert about edits goes with them; and 80.3's marked-fields condition,
  // the save-invalid line living only while a field carries a mark.
  const alerts = useSaveAlert(
    renewals,
    dirty,
    phase === 'saving',
    Object.keys(errors).length > 0,
  )

  const element = (suffix: string) =>
    document.getElementById(`${fid}-${suffix}`) as HTMLInputElement | null

  // The bar's Reload: it asks before dropping the edits, and the focus goes
  // back to the button when the answer is kept (35, 38). A clean form has
  // nothing to lose, so it reads at once, as the preset page's does (145,
  // 2h.4b's 198c).
  const askReload = useAsk(dirty, onReload, () => element('reload')?.focus())

  // 23 K.13: the cards fold, all open on a first arrival, and the last layout is
  // remembered for the page kind; a save keeps it as it is.
  const memory = useCardMemory('server-profile', CARD_IDS, [])
  /** The props that make a card of this form collapsible. */
  const folding = (id: string) => ({
    open: memory.isOpen(id),
    onToggle: () => memory.toggle(id),
    changes: changedIn(id),
    bodyId: `${fid}-${id}-card`,
  })

  /** Focus on a field: its control, else its default box, else its switch
   * (34b), the card that holds it opened first (23 K.15). */
  function focusField(key: string) {
    const card = CARD_OF[key as Key]
    if (card !== undefined) memory.open(card)
    if (key === 'Devices') {
      // A refusal focuses the checked radio (27 R5.9).
      element(`Devices-${draft.Devices.mode}`)?.focus()
      return
    }
    const control = element(`${key}-control`)
    if (control !== null && !control.disabled) {
      control.focus()
      return
    }
    const fallback =
      element(`${key}-box`) ?? element(`${SWITCH_OF[key as Key]}-control`)
    fallback?.focus()
  }

  function edit<K extends Key>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }))
    clearError(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    // 56 RO.5: the edit answers the restart offer, unless it is mid-flight.
    offer.edited()
  }

  type BoxedKey = {
    [K in Key]: Draft[K] extends Boxed ? K : never
  }[Key]

  const tick = (key: BoxedKey) => (ticked: boolean) =>
    edit(key, { ...draft[key], ticked })
  const text = (key: BoxedKey) => (text: string) =>
    edit(key, { ...draft[key], text })

  /** A thread count's auto box: unticking always focuses its textbox, empty or
   * not, so the count is typed at once (5.2). */
  const tickAuto = (key: 'Threads' | 'ThreadsBatch') => (ticked: boolean) =>
    tickBox(
      draft[key],
      ticked,
      (b) => edit(key, b),
      element(`${key}-control`),
      'always',
    )

  /** Discard: the fields back to the loaded values and the field marks cleared
   * (136). The bar's alert is left to `useSaveAlert`: Discard is one more route
   * to a clean form, so an alert with an answer button stays and one without
   * goes with the edits (198d). */
  function discard() {
    if (!dirty || saving.current) return
    setDraft(fromValues(loaded.values, doc.defaults))
    setErrors({})
    setPhase('idle')
    setIfnameRevealed(false)
    // 56 RO.5: Discard answers the restart offer, as the phase move does.
    offer.discarded()
  }

  async function save() {
    if (!dirty || saving.current) return
    const failures = checks(draft, doc.limits)
    if (failures.length > 0) {
      // Rendered first, so the focused control is announced with its error.
      flushSync(() => {
        setErrors(Object.fromEntries(failures))
        if (failures.some(([key]) => key === 'NcclSocketIfname'))
          setIfnameRevealed(true)
        alerts.setAlert({ text: t('save-invalid') })
      })
      if (failures[0]![0] === 'Devices') {
        // The pick error focuses the first GPU row, else the Only these GPUs radio (27 R5.8).
        memory.open(CARD_OF.Devices)
        ;(element('Devices-row-0') ?? element('Devices-some'))?.focus()
      } else {
        focusField(failures[0]![0])
      }
      return
    }
    saving.current = true
    setErrors({})
    alerts.setAlert(null)
    setPhase('saving')
    // 56 RO.5: a new save clears the restart offer's context, as the phase
    // move does today; the answer sets a fresh one.
    offer.answer([])
    const sent = draft
    const answer = await sendSave(id, loaded.revision, values, nameOf)
    saving.current = false
    if (answer.kind === 'saved') {
      setLoaded({ revision: answer.revision, values })
      // NS.9: the save ends the refusal's showing of the Bootstrap interface;
      // from here the AllReduce select alone decides whether it is shown.
      setIfnameRevealed(false)
      // What the user typed while it ran is kept (33b).
      setDraft((d) => (d === sent ? fromValues(values, doc.defaults) : d))
      // 26.16, 26.12: the save answers the instances that run a profile naming
      // this one (`running`): the bar offers a Restart for each, and an empty
      // list offers nothing. An answer with no ids keeps the words of today.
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
      setRestartAt(runs.started)
      return
    }
    setPhase('idle')
    switch (answer.kind) {
      // The session's answers: the bar's alert with Sign in after it (36, 36b).
      case 'signed-out':
        alerts.sessionEnded(false)
        return
      case 'revoked':
        alerts.sessionEnded(true)
        return
      case 'changed-elsewhere':
        alerts.setAlert({
          text: t('api-server-changed-elsewhere'),
          action: 'reload',
        })
        return
      case 'refused': {
        const field =
          answer.field !== undefined && Object.hasOwn(draft, answer.field)
            ? answer.field
            : undefined
        flushSync(() => {
          alerts.setAlert({ text: t('save-refused', answer.text) })
          if (field !== undefined) {
            setErrors({ [field]: answer.text })
            if (field === 'NcclSocketIfname') setIfnameRevealed(true)
          }
        })
        if (field !== undefined) focusField(field)
        return
      }
      case 'failed':
        alerts.setAlert({ text: answer.text })
    }
  }

  /** A sign-in in the bar's dialog: the page stays only for the same user;
   * the dialog closes, the alert goes, focus on Save changes (36). The
   * restart offer's Sign in is the one exception: the focus goes back to the
   * button whose restart was refused (17d review D1). */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    const offer = offerControl.current
    offerControl.current = null
    askSignIn.close(offer ?? saveId)
  }

  const v = draft
  const d = doc.defaults
  const ended = phase === 'saved-restart' && runs.settled > restartAt
  // 56 RO.2, RO.3: while the offer stands, its sentence names the instances
  // still to restart, and goes empty once every one has (the Save bar's status
  // then shows what a clean form shows, as 44a).
  const status =
    phase === 'saving'
      ? phase
      : dirty
        ? 'unsaved'
        : ended
          ? 'idle'
          : offer.ids.length > 0
            ? offer.pending.length > 0
              ? 'saved-restart-ids'
              : 'idle'
            : phase
  const shownBox = (b: Boxed, fallback: unknown) =>
    b.ticked ? shown(fallback) : b.text
  // The GPUs fieldset's values (27 R5.2 to R5.5): the probe's rows, then the
  // saved ids the probe does not list, and the as-of moment when it answered.
  const devicesOn = v.Devices.mode === 'some'
  const probeRows = probe ? probe.devices : []
  const missingIds = [
    ...new Set([...savedDevices.ids, ...v.Devices.ids]),
  ].filter((id) => !probeIds.includes(id))
  const asOf =
    probe && probe.probedAt !== null && probe.asOfShown
      ? new Date(probe.probedAt).toLocaleString(undefined, {
          dateStyle: 'medium',
          timeStyle: 'short',
        })
      : null
  // The pick error marks every GPU row (27 R5.8b), as GpuSplit's rows do.
  const devicesPick = errors.Devices === t('field-error-devices-pick')
  const describedDevices = `${fid}-Devices-hint ${fid}-Devices-status${errors.Devices !== undefined ? ` ${fid}-Devices-error` : ''}${isChanged('Devices') ? ` ${fid}-Devices-changed` : ''}`
  // The rows: the probe's GPUs, then the saved ids it does not list. While the
  // first read runs a saved id is its id alone (27 R5.4).
  const rows = [
    ...probeRows.map((one) => ({ id: one.id, text: deviceLabel(one) })),
    ...missingIds.map((id) => ({
      id,
      text: probe === undefined ? id : t('server-devices-row-missing', id),
    })),
  ]
  // The one status line of the GPUs (27 R5.10): loading, then the failure, the
  // no-probe or no-GPU line, or the as-of line; it stays rendered so the
  // announcement is the same node's text.
  const devicesLine =
    probe === undefined || devicesReading
      ? t('server-devices-loading')
      : probe === null
        ? t('server-devices-failed')
        : !probe.probeAnswered
          ? t('model-profile-gpu-no-probe')
          : probe.devices.length === 0
            ? t('node-gpu-memory-none')
            : asOf === null
              ? ''
              : t('node-gpus-probed', asOf)
  // Read again, and where the focus goes when it answers (27 R5.5f): the checked
  // radio on a read that works, Read again itself on one that fails again.
  const againFocus = useRef(false)
  const againButton = useRef<HTMLButtonElement>(null)
  function readAgainClick() {
    if (devicesReading) return
    againFocus.current = true
    onReadDevices()
  }
  useEffect(() => {
    if (devicesReading || !againFocus.current) return
    againFocus.current = false
    // The focus moves only from where the read left it: the button, or nowhere.
    const active = document.activeElement
    if (
      active !== null &&
      active !== againButton.current &&
      active !== document.body
    )
      return
    if (probe === null) againButton.current?.focus()
    else if (probe !== undefined)
      document.getElementById(`${fid}-Devices-${draft.Devices.mode}`)?.focus()
  }, [devicesReading, probe, fid, draft.Devices.mode])

  // The Bootstrap interface's rows (brief 72 1.1): the loopback row first, in
  // every read state; then the listed interfaces whose names pass brief 47's
  // rule, once the read answered; then the saved name the list lacks, picked,
  // its missing note only once the read answered. `taken` holds the names the
  // rows carry, the loopback's own first, so no listed name takes a row twice
  // and the saved name's row stands only when no listed row carries it.
  const savedIfname = savedDraft.NcclSocketIfname
  const ifnamePick =
    v.NcclSocketIfname === '' || v.NcclSocketIfname === 'lo'
      ? 'lo'
      : v.NcclSocketIfname
  const ifRows: { name: string; line: string }[] = [
    { name: 'lo', line: t('server-nccl-ifname-loopback') },
  ]
  const taken = new Set<string>(['lo'])
  if (ifaces.read === 'ok') {
    for (const one of ifaces.list) {
      if (one.loopback || taken.has(one.name) || !IFNAME.test(one.name))
        continue
      taken.add(one.name)
      ifRows.push({ name: one.name, line: ifaceLine(one) })
    }
  }
  if (
    savedIfname !== null &&
    savedIfname !== '' &&
    savedIfname !== 'lo' &&
    !taken.has(savedIfname)
  ) {
    ifRows.push({
      name: savedIfname,
      line: ifaces.read === 'ok' ? t('server-nccl-ifname-missing') : '',
    })
  }
  // The read's line under the rows (brief 72 1.3): reading while the first
  // read or a re-read runs, the failure's line when the read failed.
  const ifacesLine =
    ifaces.read === 'pending' || ifacesReading
      ? t('bind-reading')
      : ifaces.read === 'failed'
        ? t('bind-read-failed')
        : ''
  /** A radio of the Bootstrap interface checked (brief 72 1.2): a listed row
   * or the saved one sends its name; the loopback row sends what the file
   * held when it was loopback, `lo`, and nothing when it held no name, so
   * coming back to it is clean again. */
  function pickIfname(name: string) {
    edit(
      'NcclSocketIfname',
      name === 'lo' ? (savedIfname === 'lo' ? 'lo' : '') : name,
    )
  }
  // Read again of the interfaces, and where the focus goes when it answers
  // (brief 72 1.3, the GPUs' rule of 27 R5.5f): the checked radio on a read
  // that works, Read again itself on one that fails again.
  const ifAgainFocus = useRef(false)
  const ifAgainButton = useRef<HTMLButtonElement>(null)
  function readIfacesAgain() {
    if (ifacesReading) return
    ifAgainFocus.current = true
    onReadIfaces()
  }
  useEffect(() => {
    if (ifacesReading || !ifAgainFocus.current) return
    ifAgainFocus.current = false
    // The focus moves only from where the read left it: the button, or nowhere.
    const active = document.activeElement
    if (
      active !== null &&
      active !== ifAgainButton.current &&
      active !== document.body
    )
      return
    if (ifaces.read === 'failed') ifAgainButton.current?.focus()
    else document.getElementById(`${fid}-NcclSocketIfname-control`)?.focus()
  }, [ifacesReading, ifaces, fid])

  /** The GPU radios' one change: a click and an arrow key both go through it. */
  function pickMode(mode: DevicesDraft['mode']) {
    edit('Devices', { ...v.Devices, mode })
  }
  /** The arrow keys of the radio group (27 R5.10): Down and Right check the next
   * radio, Up and Left the previous one, wrapping, and the focus moves with the check. */
  function radioKey(
    e: KeyboardEvent<HTMLInputElement>,
    mode: DevicesDraft['mode'],
  ) {
    const order: DevicesDraft['mode'][] = ['all', 'some', 'none']
    const step =
      e.key === 'ArrowDown' || e.key === 'ArrowRight'
        ? 1
        : e.key === 'ArrowUp' || e.key === 'ArrowLeft'
          ? -1
          : 0
    if (step === 0) return
    e.preventDefault()
    const next =
      order[(order.indexOf(mode) + step + order.length) % order.length]!
    pickMode(next)
    element(`Devices-${next}`)?.focus()
  }
  function toggleDevice(id: string, on: boolean) {
    const ids = v.Devices.ids.filter((x) => x !== id)
    edit('Devices', { ...v.Devices, ids: on ? [...ids, id] : ids })
  }

  // A profile whose engine is not installed keeps its fields to read (98.10).
  const frozen = doc.engineAvailable === false
  return (
    <FieldsOff.Provider value={frozen}>
      <CardControls memory={memory} />
      <Card title={t('server-network')} {...folding('network')}>
        <DefaultBoxField
          id={`${fid}-OpencodeBaseUrl`}
          changed={isChanged('OpencodeBaseUrl')}
          label={t('server-base-url')}
          hint={t('server-base-url-hint')}
          error={errors.OpencodeBaseUrl}
          box={t('field-default')}
          ticked={v.OpencodeBaseUrl.ticked}
          text={shownBox(v.OpencodeBaseUrl, d.OpencodeBaseUrl)}
          onTick={tick('OpencodeBaseUrl')}
          onText={text('OpencodeBaseUrl')}
        />
        <SecretField
          id={`${fid}-OpencodeApiKey`}
          changed={isChanged('OpencodeApiKey')}
          label={t('server-api-key')}
          hint={t('server-api-key-hint')}
          error={errors.OpencodeApiKey}
          box={t('field-no-key')}
          ticked={v.OpencodeApiKey.ticked}
          value={boxText(v.OpencodeApiKey)}
          onTick={tick('OpencodeApiKey')}
          onText={text('OpencodeApiKey')}
        />
      </Card>
      <Card title={t('server-resources')} {...folding('resources')}>
        <fieldset
          className={fieldClass(isChanged('Devices'))}
          aria-labelledby={`${fid}-Devices-label`}
          aria-describedby={describedDevices}
        >
          <legend>
            <span className="field-label" id={`${fid}-Devices-label`}>
              {t('server-devices')}
            </span>
          </legend>
          <div className="field-control devices-control">
            <p id={`${fid}-Devices-hint`} className="field-hint">
              {t('server-devices-hint')}
            </p>
            <p id={`${fid}-Devices-status`} role="status" className="muted">
              {devicesLine}
            </p>
            {/* Read again stays enabled on a frozen form: a read changes nothing. */}
            {probe === null ? (
              <button
                type="button"
                className="secondary"
                ref={againButton}
                aria-disabled={devicesReading || undefined}
                onClick={readAgainClick}
              >
                {t('read-again')}
              </button>
            ) : null}
            <ul role="list" className="check-list">
              {[
                { mode: 'all' as const, text: t('server-devices-all') },
                { mode: 'some' as const, text: t('server-devices-some') },
                { mode: 'none' as const, text: t('server-devices-none') },
              ].map((one) => (
                <li key={one.mode}>
                  <label className="check">
                    <input
                      type="radio"
                      disabled={frozen}
                      name={`${fid}-Devices`}
                      id={`${fid}-Devices-${one.mode}`}
                      checked={v.Devices.mode === one.mode}
                      tabIndex={v.Devices.mode === one.mode ? 0 : -1}
                      onChange={() => pickMode(one.mode)}
                      onKeyDown={(e) => radioKey(e, one.mode)}
                    />
                    {one.text}
                  </label>
                  {one.mode === 'some' && devicesOn ? (
                    <ul role="list" className="check-list devices-rows">
                      {rows.map((row) => (
                        <li key={row.id}>
                          <label className="check">
                            <input
                              type="checkbox"
                              disabled={frozen}
                              id={`${fid}-Devices-row-${rows.indexOf(row)}`}
                              aria-invalid={devicesPick ? 'true' : undefined}
                              aria-describedby={
                                devicesPick ? `${fid}-Devices-error` : undefined
                              }
                              checked={v.Devices.ids.includes(row.id)}
                              onChange={(e) =>
                                toggleDevice(row.id, e.target.checked)
                              }
                            />
                            <span>{withId(row.text, row.id)}</span>
                          </label>
                        </li>
                      ))}
                    </ul>
                  ) : null}
                </li>
              ))}
            </ul>
            {errors.Devices !== undefined ? (
              <FieldError id={`${fid}-Devices-error`} text={errors.Devices} />
            ) : null}
          </div>
          {isChanged('Devices') && <ChangedText id={`${fid}-Devices`} />}
        </fieldset>
        <DefaultBoxField
          id={`${fid}-Threads`}
          changed={isChanged('Threads')}
          label={t('server-cpu-threads')}
          hint={t('server-cpu-threads-hint')}
          error={errors.Threads}
          box={t('field-auto')}
          numeric
          ticked={v.Threads.ticked}
          text={boxText(v.Threads)}
          onTick={tickAuto('Threads')}
          onText={text('Threads')}
        />
        <DefaultBoxField
          id={`${fid}-ThreadsBatch`}
          changed={isChanged('ThreadsBatch')}
          label={t('server-batch-threads')}
          hint={t('server-batch-threads-hint')}
          error={errors.ThreadsBatch}
          box={t('field-auto')}
          numeric
          ticked={v.ThreadsBatch.ticked}
          text={boxText(v.ThreadsBatch)}
          onTick={tickAuto('ThreadsBatch')}
          onText={text('ThreadsBatch')}
        />
        <DefaultBoxField
          id={`${fid}-ModelsMax`}
          changed={isChanged('ModelsMax')}
          label={t('server-max-models')}
          hint={t('server-max-models-hint')}
          error={errors.ModelsMax}
          box={t('field-default')}
          numeric
          ticked={v.ModelsMax.ticked}
          text={shownBox(v.ModelsMax, d.ModelsMax)}
          onTick={tick('ModelsMax')}
          onText={text('ModelsMax')}
        />
        <DefaultBoxField
          id={`${fid}-ModelsMemoryMargin`}
          changed={isChanged('ModelsMemoryMargin')}
          label={t('server-memory-margin')}
          hint={t('server-memory-margin-hint')}
          error={errors.ModelsMemoryMargin}
          box={t('field-default')}
          numeric
          unit="MiB"
          ticked={v.ModelsMemoryMargin.ticked}
          text={shownBox(v.ModelsMemoryMargin, d.ModelsMemoryMargin)}
          onTick={tick('ModelsMemoryMargin')}
          onText={text('ModelsMemoryMargin')}
        />
        <SelectField
          id={`${fid}-MoeCacheDirectIo`}
          changed={isChanged('MoeCacheDirectIo')}
          error={errors.MoeCacheDirectIo}
          label={t('server-moe-direct-io')}
          hint={t('server-moe-direct-io-hint')}
          options={[
            { value: 'default', text: t('option-default') },
            { value: 'on', text: t('option-on') },
            { value: 'off', text: t('option-off') },
          ]}
          value={v.MoeCacheDirectIo}
          onChange={(s) => edit('MoeCacheDirectIo', s)}
        />
      </Card>
      <Card title={t('server-advanced')} {...folding('advanced')}>
        <CheckboxField
          id={`${fid}-Webui`}
          changed={isChanged('Webui')}
          label={t('server-web-ui')}
          hint={t('server-web-ui-hint')}
          error={errors.Webui}
          toggle={t('server-web-ui-toggle')}
          checked={v.Webui}
          onChange={(c) => edit('Webui', c)}
        />
        <CheckboxField
          id={`${fid}-WebuiMcpProxy`}
          changed={isChanged('WebuiMcpProxy')}
          label={t('server-mcp-proxy')}
          hint={t('server-mcp-proxy-hint')}
          error={errors.WebuiMcpProxy}
          toggle={t('server-mcp-proxy-toggle')}
          checked={v.WebuiMcpProxy}
          disabled={!v.Webui}
          onChange={(c) => edit('WebuiMcpProxy', c)}
        />
        <SelectField
          id={`${fid}-LogVerbosity`}
          changed={isChanged('LogVerbosity')}
          error={errors.LogVerbosity}
          label={t('server-log-level')}
          hint={t('server-log-level-hint')}
          options={LOG_LEVELS.map((text, i) => ({ value: String(i), text }))}
          value={v.LogVerbosity}
          onChange={(s) => edit('LogVerbosity', s)}
        />
      </Card>
      <Card
        title={t('server-snapshots')}
        intro={t('server-snapshots-intro')}
        {...folding('snapshots')}
      >
        <CheckboxField
          id={`${fid}-SaveStateOnShutdown`}
          changed={isChanged('SaveStateOnShutdown')}
          label={t('server-save-on-shutdown')}
          hint={t('server-save-on-shutdown-hint')}
          error={errors.SaveStateOnShutdown}
          toggle={t('server-save-on-shutdown-toggle')}
          checked={v.SaveStateOnShutdown}
          onChange={(c) => edit('SaveStateOnShutdown', c)}
        />
        <TextField
          id={`${fid}-StateDir`}
          changed={isChanged('StateDir')}
          label={t('server-snapshot-folder')}
          hint={t('server-snapshot-folder-hint')}
          error={errors.StateDir}
          value={v.StateDir}
          placeholder={folderPlaceholder(d.StateDir)}
          disabled={!v.SaveStateOnShutdown}
          onChange={(s) => edit('StateDir', s)}
        />
      </Card>
      <Card
        title={t('server-sdk')}
        intro={t('server-sdk-intro')}
        {...folding('sdk')}
      >
        <div className="subgroup">
          <h4>{'CUDA'}</h4>
          <p className="intro">{t('server-cuda-nothing')}</p>
        </div>
        <div className="subgroup">
          <h4>{'ROCm'}</h4>
          <SelectField
            id={`${fid}-RocblasUseHipblaslt`}
            changed={isChanged('RocblasUseHipblaslt')}
            error={errors.RocblasUseHipblaslt}
            label="hipBLASLt"
            hint={t('server-hipblaslt-hint')}
            options={[
              { value: 'default', text: t('option-default') },
              { value: 'on', text: t('option-on') },
              { value: 'off', text: t('option-off') },
            ]}
            value={v.RocblasUseHipblaslt}
            onChange={(s) => edit('RocblasUseHipblaslt', s)}
          />
          <CheckboxField
            id={`${fid}-RocmHostMemoryGtt`}
            changed={isChanged('RocmHostMemoryGtt')}
            label={t('server-rocm-gtt')}
            hint={t('server-rocm-gtt-hint')}
            error={errors.RocmHostMemoryGtt}
            toggle={t('server-rocm-gtt-toggle')}
            checked={v.RocmHostMemoryGtt}
            onChange={(c) => edit('RocmHostMemoryGtt', c)}
          />
          <CheckboxField
            id={`${fid}-RocprofAttach`}
            changed={isChanged('RocprofAttach')}
            label={t('server-profiler-attach')}
            hint={t('server-profiler-attach-hint')}
            error={errors.RocprofAttach}
            toggle={t('server-profiler-attach-toggle')}
            checked={v.RocprofAttach}
            onChange={(c) => edit('RocprofAttach', c)}
          />
        </div>
        <div className="subgroup">
          <h4>{t('server-cuda-and-rocm')}</h4>
          <SelectField
            id={`${fid}-CudaAllreduce`}
            changed={isChanged('CudaAllreduce')}
            error={errors.CudaAllreduce}
            label={t('server-allreduce')}
            hint={t('server-allreduce-hint')}
            options={[
              { value: 'default', text: t('option-default') },
              { value: 'nccl', text: 'nccl' },
              { value: 'internal', text: t('option-internal') },
              { value: 'none', text: t('option-none') },
            ]}
            value={v.CudaAllreduce}
            onChange={(s) => {
              setIfnameRevealed(false)
              edit('CudaAllreduce', s)
            }}
          />
          {/* Brief 47, brief 72: the Bootstrap interface under the AllReduce
              choice: shown at `nccl` and `default`, hidden under `internal`
              and `none`, where the saved name stays in the draft; a check or
              refusal shows it and keeps it shown until the select changes or
              a save succeeds (NS.9, fe/DESIGN.md). The control is a radio
              list of the node's interfaces (brief 72): the loopback row
              first, then the listed interfaces whose names pass the rule,
              then the saved name the list lacks. Checking a radio writes
              nothing (3.2.2 On Input); the page's Save sends the document. */}
          {v.NcclSocketIfname !== null &&
            (v.CudaAllreduce === 'nccl' ||
              v.CudaAllreduce === 'default' ||
              ifnameRevealed) && (
              <GroupField
                id={`${fid}-NcclSocketIfname`}
                changed={isChanged('NcclSocketIfname')}
                label={t('server-nccl-ifname')}
                hint={t('server-nccl-ifname-hint')}
                error={errors.NcclSocketIfname}
              >
                <ul className="check-list devices-rows" role="list">
                  {ifRows.map((row, index) => {
                    const checked = ifnamePick === row.name
                    const marked =
                      checked && errors.NcclSocketIfname !== undefined
                    const lineId = `${fid}-NcclSocketIfname-line-${index}`
                    return (
                      <li key={row.name}>
                        <label className="check">
                          <input
                            type="radio"
                            disabled={frozen}
                            name={`${fid}-NcclSocketIfname`}
                            id={
                              checked
                                ? `${fid}-NcclSocketIfname-control`
                                : undefined
                            }
                            value={row.name}
                            checked={checked}
                            tabIndex={checked ? 0 : -1}
                            aria-invalid={marked ? 'true' : undefined}
                            aria-describedby={
                              [
                                ...(row.line === '' ? [] : [lineId]),
                                ...(marked
                                  ? [`${fid}-NcclSocketIfname-error`]
                                  : []),
                              ].join(' ') || undefined
                            }
                            onChange={() => pickIfname(row.name)}
                          />
                          <span className="gpu-id">{row.name}</span>
                        </label>
                        {row.line !== '' && (
                          <p className="muted" id={lineId}>
                            <BindLine text={row.line} />
                          </p>
                        )}
                      </li>
                    )
                  })}
                </ul>
                {ifacesLine !== '' && <p className="muted">{ifacesLine}</p>}
                {/* The read answered with no listed row of its own: `taken`
                    holds the loopback's name and the listed ones (brief 72
                    1.3). */}
                {ifaces.read === 'ok' && taken.size === 1 && (
                  <p className="muted">{t('bind-none-found')}</p>
                )}
                {ifaces.read === 'failed' && (
                  <button
                    type="button"
                    className="secondary"
                    ref={ifAgainButton}
                    aria-disabled={ifacesReading || undefined}
                    onClick={readIfacesAgain}
                  >
                    {t('bind-read-again')}
                  </button>
                )}
              </GroupField>
            )}
          <CheckboxField
            id={`${fid}-CudaDisableGraphs`}
            changed={isChanged('CudaDisableGraphs')}
            label={t('server-gpu-graphs')}
            hint={t('server-gpu-graphs-hint')}
            error={errors.CudaDisableGraphs}
            toggle={t('server-gpu-graphs-toggle')}
            checked={v.CudaDisableGraphs}
            onChange={(c) => edit('CudaDisableGraphs', c)}
          />
        </div>
        <div className="subgroup">
          <h4>{'llama.cpp'}</h4>
          <CheckboxField
            id={`${fid}-AttnRotDisable`}
            changed={isChanged('AttnRotDisable')}
            label={t('server-kv-rotation')}
            hint={t('server-kv-rotation-hint')}
            error={errors.AttnRotDisable}
            toggle={t('server-kv-rotation-toggle')}
            checked={v.AttnRotDisable}
            onChange={(c) => edit('AttnRotDisable', c)}
          />
        </div>
      </Card>
      {/* 22 D2.5 with the user's L2.B1 of 2026-11-26: the bar is the form's last
          element, after every card, and the sheet sticks it to the viewport's
          bottom edge, so Tab walks the fields before the bar and the bar floats
          over the end of the form. 22 D4.30 with L2.A2 orders its group
          Discard, Save changes, Delete; 22 D4.11 keeps the confirm in the bar,
          so it outlives the cards and the bar grows for it. */}
      {frozen ? (
        <FrozenDelete pageDelete={pageDelete} />
      ) : (
        <SaveBar
          bar={bar}
          status={status}
          alert={alerts.alert}
          dirty={dirty}
          saving={phase === 'saving'}
          reloadId={`${fid}-reload`}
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
          deleteId={pageDelete?.id}
          deleteLabel={pageDelete?.label}
          onDelete={pageDelete?.onOpen}
          deleteDisabled={pageDelete?.disabled}
          deleteExpanded={pageDelete?.expanded}
          deleteHint={pageDelete?.reason}
          deleteReasonId={pageDelete?.reasonId}
          restartNames={offer.pending.map((one) => nameOf(one)).join(', ')}
        >
          {phase.startsWith('saved') && (
            <NotConvergedBar rows={unfit} nameOf={nameOf} />
          )}
          {/* 16 17d.3a: the restart the save left to make, a row of the bar under
            its buttons, the bar being sticky so the offer stays in reach. An
            edit answers it, as it answers the status line; 56 RO.5 keeps it
            across an edit while it is mid-flight, and 56 RO.3 lets it leave
            one paragraph once every instance has restarted. */}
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
          {pageDelete?.children}
        </SaveBar>
      )}
      {askReload.asking && (
        <DiscardDialog onKeep={askReload.keep} onDiscard={askReload.confirm} />
      )}
      {askSignIn.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => askSignIn.close()} />
      )}
    </FieldsOff.Provider>
  )
}

/** The Delete of a profile whose engine is not installed (98.10): the bar's
 * Save is not drawn, the Delete and its confirm are. */
export function FrozenDelete({ pageDelete }: { pageDelete?: PageDelete }) {
  if (pageDelete === undefined) return null
  return (
    <div className="save-actions">
      <button
        id={pageDelete.id}
        type="button"
        className="secondary save-bar-delete"
        aria-disabled={pageDelete.disabled ? 'true' : undefined}
        aria-expanded={pageDelete.expanded ? 'true' : 'false'}
        onClick={pageDelete.disabled ? undefined : pageDelete.onOpen}
      >
        {pageDelete.label}
      </button>
      {pageDelete.children}
    </div>
  )
}
