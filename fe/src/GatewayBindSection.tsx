// The Address and limits section of the Gateway page (fe/briefs/68-gateway-settings.md,
// slices GQ5a1 and GQ5a2; the conversation stickiness of
// fe/briefs/75-affinity-ttl.md, slice GW5d; the Bind choice and the Port of
// fe/briefs/66-bind-choice.md, slice 66a; the keepalive switch and its three
// figures of fe/briefs/77-gateway-keepalive.md, slices KA2a and KA2b): where
// the gateway listens and how many requests it takes on, saved by one Save
// through PUT /api/settings/gateway with the members that changed ({value:
// {bind, port?, inFlight?, queueLength?, queueWait?, bodySize?, affinityTtl?,
// keepalive?, keepaliveIdle?, keepaliveInterval?, keepaliveCount?, switch*?},
// expected: the gateway row's revision}). The nine switching figures
// (fe/briefs/133-switching-figures-and-session-timeout.md, slice 133b) are
// one table, SWITCH; a Save of them alone restarts nothing.
// A save that changes the Bind or the Port to a public choice asks first
// (decision 5): the confirm group names the public addresses and its verb sends.
// After a 204 the section reads the settings again and says the gateway is
// restarting or not running (BC.9, GQ.7). A 422 refusal lands under the field
// its key or its `field` names; a 409 rebases the section on the fresh row, a
// field the user edited that changed elsewhere keeping the clash line and its
// Use this value (BC.10, GQ.9). The web UI's section keeps SaveSection and the
// shared helpers below; this is the gateway's own (DESIGN.md 5.2 "Section
// save").
import { Fragment, useEffect, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import {
  BindChoice,
  bindFieldsOf,
  canonicalBind,
  firstTicked,
  listedRows,
  pendingRows,
  publicAddresses,
  type BindInterface,
  type BindMode,
  type BindRow,
} from './BindChoice.tsx'
import { Check, DefaultBoxField, GroupField } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { useDirtyReport, useWarnOnLeave } from './SaveBar.tsx'
import { defaultIs, Notice } from './Settings.tsx'
import type { Session, SignedOut } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'

/** The saved row the section compares with and sends as `expected`: the read's
 * until a save writes, a 409 rebases or a write that may have landed reads
 * again, then the fresh value. `reason` is the row's refusal, the field's notice
 * (55 NS4c.2, 36 NS3.9: it follows the reach line), null when the read carries
 * none. `legacy` is the earlier literal while the file holds no `Bind` (brief
 * 66, 2.4), null once the row is a choice; the section's Notice names it with
 * the file (66b). `revision` is the `gateway.listen` row's revision; the
 * gateway's own Save sends the `gateway` row's revision instead (GQ.5), so this
 * section carries it without sending it. */
export type Saved = {
  bind: string | null
  port: number | null
  revision: string
  reason: { key: string; args: string[] } | null
  legacy: string | null
}

/** The row's reason as the field's notice shows it: the parsed refusal, null
 * when the row carries none or one of another shape. */
export function reasonOf(v: unknown): { key: string; args: string[] } | null {
  const row =
    typeof v === 'object' && v !== null && !Array.isArray(v)
      ? (v as Record<string, unknown>)
      : {}
  return row.reason === null || row.reason === undefined
    ? null
    : apiError(row.reason)
}

/** The gateway row and unit's state of a read after the save (BC.9, GQ.7). */
type ReadBack = {
  bind: string | null
  port: number | null
  revision: string
  reason: { key: string; args: string[] } | null
  legacy: string | null
  figures: Figures
  gatewayRevision: string
  state: string
  /** The listen row's effective address (GQ5a5 review D1), null when the
   * row carries none. */
  effective: string | null
  /** The listen row's `urls`, null when it carries none. */
  urls: string[] | null
  /** The read's `open` (68 NK4) when it carries one as a string (GQ5a5
   * review D2b); absent when it carries none. */
  open?: string
}

/** The row a landed read leaves, said to the page after the section's own
 * read (GQ5a5 review D1, D2b): the saved address the last key's delete
 * Notice and the Client base URL follow, and the read's `open` when it
 * carries one, which the keyless region follows. */
export type Landed = {
  bind: string | null
  effective: string | null
  urls: string[] | null
  /** The read's `open` (68 NK4) when it carries one; absent when it carries
   * none, the page then keeping its last known value. */
  open?: string
}

/** The section's alert after a failure with no field or a 409: `signIn` adds
 * the Sign in button, `error` the error colour (the rebased words are no
 * error), as SaveSection's (55 NS4c.8). */
type SectionAlert = { text: string; signIn: boolean; error: boolean }

/** The row the address lives in, and the row the four limits live in (GQ.2). */
const SETTING_LISTEN = 'gateway.listen'
const SETTING_GATEWAY = 'gateway'

/** The file the section's legacy Notice names: the path stays a literal, not a
 * string (66b BW.7). */
const FILE = 'gateway.ini'

/** The names a bind carries, in its order. */
export function names(bind: string | null): string[] {
  if (bind === null || bind === 'all') return []
  return bind
    .split(',')
    .map((one) => one.trim())
    .filter((one) => one !== '')
}

/** The mode of a row's bind: `all` checks All, a list checks Only these with
 * its names, null (a value the manager has not converted, 2.4) checks neither. */
export function initialMode(bind: string | null): BindMode {
  if (bind === 'all') return 'all'
  return bind === null ? 'none' : 'only'
}

/** The words a bind names for the clash line: `all` says all interfaces, else
 * the names as the bind carries them. */
export function bindWords(bind: string | null): string {
  if (bind === 'all') return t('bind-words-all')
  return bind ?? ''
}

/** The 422 refusal's text and the field it lands in (BC.10, and the rest of
 * the shared table of 55 NS4c.7 under the Port, whatever field the reply
 * names). The port refusals mark the port input;
 * `node-listen-unavailable` names the port the page sent, not the argument
 * (BC.10). The bind refusals' control is set by the caller (BC.10). A key the
 * page has no text for shows api-other with it. Shared with the Web UI's
 * section (66b BW.6): the two sections refuse with the one table. */
export function refusal422(
  key: string,
  args: string[],
  port: number,
): { text: string; area: 'bind' | 'port'; invalid: string } {
  switch (key) {
    case 'bind-interface-unknown':
      return {
        text: t('api-bind-interface-unknown', ...args),
        area: 'bind',
        invalid: '',
      }
    case 'bind-no-address':
      return { text: t('api-bind-no-address'), area: 'bind', invalid: '' }
    case 'bind-loopback-interface':
      return {
        text: t('api-bind-loopback-interface'),
        area: 'bind',
        invalid: '',
      }
    case 'bind-invalid':
      return { text: t('api-bind-invalid'), area: 'bind', invalid: '' }
    case 'node-listen-invalid':
      return {
        text: t('settings-port-out-of-range'),
        area: 'port',
        invalid: 'port',
      }
    case 'node-port-in-engine-range':
      return {
        text: t('api-node-port-in-engine-range', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'node-listen-unavailable':
      return {
        text: t('settings-bind-unavailable', String(port)),
        area: 'port',
        invalid: 'port',
      }
    case 'bff-port-in-use':
      return { text: t('api-bff-port-in-use'), area: 'port', invalid: 'port' }
    case 'address-in-use':
      return {
        text: t('settings-port-held-instance', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'gateway-port-in-use':
      return {
        text: t('api-gateway-port-in-use'),
        area: 'port',
        invalid: 'port',
      }
    // The rest of the shared table of 55 NS4c.7: the gateway's own refusals
    // and the range's, all under the Port (57 decision 5), whatever field the
    // reply names.
    case 'gateway-not-installed':
      return {
        text: t('api-gateway-not-installed'),
        area: 'port',
        invalid: 'port',
      }
    case 'engine-ports-invalid':
      return {
        text: t('api-engine-ports-invalid', ...args),
        area: 'port',
        invalid: 'port',
      }
    case 'engine-ports-hold-component': {
      const [range = '', service = '', held = ''] = args
      const holder =
        service === 'private-ai-bff'
          ? t('settings-holder-bff')
          : service === 'private-ai-gateway'
            ? t('settings-holder-gateway')
            : service
      return {
        text: t('api-engine-ports-hold-component', range, holder, held),
        area: 'port',
        invalid: 'port',
      }
    }
    default:
      return { text: t('api-other', key), area: 'port', invalid: 'port' }
  }
}

/** The control a bind refusal marks (BC.10, amended by 66b): under All
 * interfaces the All radio, whose boxes stay visible but disabled and so can
 * take no mark (66a review, BC.10); else the ticked box `args[0]` names when
 * the save ticked it (the refusal is about that box, 66b BW.6), else the first
 * ticked box the save added or the first ticked one (66a review D1). */
export function refusalMark(
  args: string[],
  mode: BindMode,
  rows: BindRow[],
  checked: string[],
  savedNames: string[],
): string {
  if (mode !== 'all' && args[0] !== undefined && checked.includes(args[0]))
    return args[0]
  return firstTicked(mode, rows, checked, savedNames)
}

/** One of the five limits of the `gateway` row (GQ.2; the fifth, the
 * conversation stickiness, 75 AT.2): the file's line (`value`, null when the
 * line is absent) and the figure in use. The bff sends the line as the file
 * holds it, so `value` may be a string: `figuresOf` reads a whole-digits
 * string as its number and any other string is held as written (77 KA.1). */
export type Figure = { value: number | string | null; effective: number }

/** The five limits of the `gateway` row (GQ.2, 75 AT.2), the keepalive switch
 * and its three figures (77 KA.2). */
export type Figures = {
  inFlight: Figure
  queueLength: Figure
  queueWait: Figure
  bodySize: Figure
  affinityTtl: Figure
  keepalive: KeepaliveSwitch
  keepaliveIdle: Figure
  keepaliveInterval: Figure
  keepaliveCount: Figure
} & Record<SwitchName, Figure>

type SwitchName =
  | 'switchStay'
  | 'switchIdle'
  | 'switchWait'
  | 'switchHeld'
  | 'switchCooling'
  | 'switchClose'
  | 'switchStop'
  | 'switchStart'
  | 'switchRetryAfter'

/** One switching figure (brief 133 section 3). `min`, `max` and `def` are in
 * the field's unit; the file and the API carry a `min` field in whole seconds.
 * `folded` ones are in the closed `details`. The row carries no default: the
 * page holds them beside the bounds. */
type SwitchFigure = {
  id: string
  unit: 'min' | 's' | 'requests'
  min: number
  max: number
  def: number
  folded: boolean
  label: () => string
  hint: () => string
}

/** The switching figures, in the order the section shows and checks them. */
const SWITCH: Record<SwitchName, SwitchFigure> = {
  switchStay: {
    id: 'switch-stay',
    unit: 'min',
    min: 0,
    max: 1440,
    def: 2,
    folded: false,
    label: () => t('settings-gateway-switch-stay'),
    hint: () => t('settings-gateway-switch-stay-hint'),
  },
  switchIdle: {
    id: 'switch-idle',
    unit: 's',
    min: 0,
    max: 3600,
    def: 0,
    folded: false,
    label: () => t('settings-gateway-switch-idle'),
    hint: () => t('settings-gateway-switch-idle-hint'),
  },
  switchWait: {
    id: 'switch-wait',
    unit: 'min',
    min: 1,
    max: 60,
    def: 15,
    folded: false,
    label: () => t('settings-gateway-switch-wait'),
    hint: () => t('settings-gateway-switch-wait-hint'),
  },
  switchHeld: {
    id: 'switch-held',
    unit: 'requests',
    min: 1,
    max: 256,
    def: 16,
    folded: false,
    label: () => t('settings-gateway-switch-held'),
    hint: () => t('settings-gateway-switch-held-hint'),
  },
  switchCooling: {
    id: 'switch-cooling',
    unit: 'min',
    min: 1,
    max: 1440,
    def: 10,
    folded: true,
    label: () => t('settings-gateway-switch-cooling'),
    hint: () => t('settings-gateway-switch-cooling-hint'),
  },
  switchClose: {
    id: 'switch-close',
    unit: 's',
    min: 5,
    max: 60,
    def: 5,
    folded: true,
    label: () => t('settings-gateway-switch-close'),
    hint: () => t('settings-gateway-switch-close-hint'),
  },
  switchStop: {
    id: 'switch-stop',
    unit: 's',
    min: 340,
    max: 510,
    def: 340,
    folded: true,
    label: () => t('settings-gateway-switch-stop'),
    hint: () => t('settings-gateway-switch-stop-hint'),
  },
  switchStart: {
    id: 'switch-start',
    unit: 's',
    min: 60,
    max: 670,
    def: 670,
    folded: true,
    label: () => t('settings-gateway-switch-start'),
    hint: () => t('settings-gateway-switch-start-hint'),
  },
  switchRetryAfter: {
    id: 'switch-retry-after',
    unit: 's',
    min: 1,
    max: 3600,
    def: 30,
    folded: true,
    label: () => t('settings-gateway-switch-retry-after'),
    hint: () => t('settings-gateway-switch-retry-after-hint'),
  },
}

const SWITCH_NAMES = Object.keys(SWITCH) as SwitchName[]

/** The fields the short-wait Notice compares and is described on (133.25). */
const SHORT_WAIT: SwitchName[] = ['switchStay', 'switchIdle', 'switchWait']

function isSwitch(name: string): name is SwitchName {
  return Object.hasOwn(SWITCH, name)
}

/** One value per switching figure. */
function ofSwitch<T>(
  one: (s: SwitchFigure, name: SwitchName) => T,
): Record<SwitchName, T> {
  return Object.fromEntries(
    SWITCH_NAMES.map((name) => [name, one(SWITCH[name], name)]),
  ) as Record<SwitchName, T>
}

function switchUnit({ unit }: SwitchFigure): string {
  return unit === 'requests' ? t('settings-gateway-unit-requests') : unit
}

/** The keepalive switch of the `gateway` row (77 KA.2): the file's line
 * (`value`, a boolean, null when the file has no line or a line that is no
 * boolean) and the state in use. Not a figure: the switch has its own row of
 * controls (KA.3), kept apart from the nine figures. */
export type KeepaliveSwitch = { value: boolean | null; effective: boolean }

/** The `gateway` row's five figures, the keepalive switch and its three
 * figures, null when the row or one of them is of another shape (the page's
 * read fails with it, GQ.1, 75 AT.2, 77 KA.2). A figure's `value` is read as
 * the API sends it: null, absent, a number, or the file's line as text, a
 * whole-digits string reading as its number and any other string held as
 * written (77 KA.1). The switch's `value` is a boolean, null or absent, and
 * its `effective` a boolean; any other shape fails the read (KA.2). */
export function figuresOf(v: unknown): Figures | null {
  if (!isRecord(v)) return null
  const one = (x: unknown): Figure | null => {
    if (!isRecord(x)) return null
    if (typeof x.effective !== 'number') return null
    if (x.value === undefined || x.value === null)
      return { value: null, effective: x.effective }
    if (typeof x.value === 'number')
      return { value: x.value, effective: x.effective }
    if (typeof x.value === 'string')
      return {
        value: /^\d+$/.test(x.value) ? Number(x.value) : x.value,
        effective: x.effective,
      }
    return null
  }
  const keepaliveSwitch = (x: unknown): KeepaliveSwitch | null => {
    if (!isRecord(x)) return null
    if (typeof x.effective !== 'boolean') return null
    if (x.value === undefined || x.value === null)
      return { value: null, effective: x.effective }
    if (typeof x.value === 'boolean')
      return { value: x.value, effective: x.effective }
    return null
  }
  const inFlight = one(v.inFlight)
  const queueLength = one(v.queueLength)
  const queueWait = one(v.queueWait)
  const bodySize = one(v.bodySize)
  const affinityTtl = one(v.affinityTtl)
  const keepalive = keepaliveSwitch(v.keepalive)
  const keepaliveIdle = one(v.keepaliveIdle)
  const keepaliveInterval = one(v.keepaliveInterval)
  const keepaliveCount = one(v.keepaliveCount)
  if (
    inFlight === null ||
    queueLength === null ||
    queueWait === null ||
    bodySize === null ||
    affinityTtl === null ||
    keepalive === null ||
    keepaliveIdle === null ||
    keepaliveInterval === null ||
    keepaliveCount === null
  )
    return null
  const switching = ofSwitch((_, name) => one(v[name]))
  if (Object.values(switching).includes(null)) return null
  return {
    ...(switching as Record<SwitchName, Figure>),
    inFlight,
    queueLength,
    queueWait,
    bodySize,
    affinityTtl,
    keepalive,
    keepaliveIdle,
    keepaliveInterval,
    keepaliveCount,
  }
}

/** The five limits and the three keepalive figures, in the order the section
 * shows them (GQ.2, 75 AT.1, 77 KA.3). The keepalive switch is not a figure:
 * it is kept apart, with its own state and controls (KA.3). */
type FigureName =
  | 'inFlight'
  | 'queueLength'
  | 'queueWait'
  | 'bodySize'
  | 'affinityTtl'
  | 'keepaliveIdle'
  | 'keepaliveInterval'
  | 'keepaliveCount'
  | SwitchName

/** One limit's control state: the Default box ticked (the input disabled,
 * showing the default) or not (the input holds the typed text). `held` is the
 * text the input held before the tick, the one unticking brings back. */
type FigureState = { ticked: boolean; text: string; held?: string }

/** The keepalive switch's control state (77 KA.4): the Default box ticked,
 * "On" disabled and showing the state in use, or not, "On" enabled over the
 * state it holds. */
type KeepaliveControl = { ticked: boolean; on: boolean }

/** The control id prefix of each limit (GQ.1, 77 KA.3):
 * `gateway-settings-<id>`. */
const FIGURE_IDS: Record<FigureName, string> = {
  inFlight: 'in-flight',
  queueLength: 'queue-length',
  queueWait: 'queue-wait',
  bodySize: 'body-size',
  affinityTtl: 'affinity-ttl',
  keepaliveIdle: 'keepalive-idle',
  keepaliveInterval: 'keepalive-interval',
  keepaliveCount: 'keepalive-count',
  ...ofSwitch((s) => s.id),
}

/** Each limit's bounds, default and unit (a count has none), the page's
 * constants from the architecture's table (the row carries none, GQ.2, 77
 * section 0.3); the defaults are those of pai-core's `gateway_cfg.rs`; the
 * server checks the bounds again (principle 2). The stickiness's figures are
 * minutes (75 section 1); the file and the API carry its figure in whole
 * seconds. The three keepalive figures read seconds (77 KA.3, decision 1d). */
const FIGURE_BOUNDS: Record<
  FigureName,
  { min: number; max: number; def: number; unit?: 's' | 'MiB' | 'min' }
> = {
  inFlight: { min: 1, max: 1024, def: 32 },
  queueLength: { min: 0, max: 4096, def: 256 },
  queueWait: { min: 1, max: 3600, def: 30, unit: 's' },
  bodySize: { min: 1, max: 1024, def: 32, unit: 'MiB' },
  affinityTtl: { min: 1, max: 1440, def: 60, unit: 'min' },
  keepaliveIdle: { min: 10, max: 7200, def: 30, unit: 's' },
  keepaliveInterval: { min: 1, max: 300, def: 10, unit: 's' },
  keepaliveCount: { min: 1, max: 127, def: 3 },
  ...ofSwitch(({ min, max, def, unit }) => ({
    min,
    max,
    def,
    unit: unit === 'requests' ? undefined : unit,
  })),
}

/** A limit's Default box label: its default, a count without its unit
 * (133.13). */
function boxLabel(name: FigureName): string {
  const { def, unit } = FIGURE_BOUNDS[name]
  return unit === undefined
    ? t('settings-default-is', String(def))
    : defaultIs(String(def), unit)
}

/** The limits and the keepalive figures in the order the section shows them
 * and the checks run in (GQ.2, GQ.6, 75 AT.1, AT.6, 77 KA.3, KA.7). The
 * keepalive switch is not among them: it is not a figure (KA.3). */
const FIGURE_NAMES: FigureName[] = [
  'inFlight',
  'queueLength',
  'queueWait',
  'bodySize',
  'affinityTtl',
  'keepaliveIdle',
  'keepaliveInterval',
  'keepaliveCount',
  ...SWITCH_NAMES,
]

/** The three keepalive figures the switch enables (77 KA.5, KA.7): the marks
 * and the focus of one of their errors land on "On" (or, under it, on the
 * Default box) while keepalive is off and the field is disabled. */
const KA_FIGURES: FigureName[] = [
  'keepaliveIdle',
  'keepaliveInterval',
  'keepaliveCount',
]

/** Whether a name is one of the three keepalive figures (77 KA.7). */
function isKaFigure(name: string): boolean {
  return (KA_FIGURES as string[]).includes(name)
}

/** Each limit's label, for the clash alert that names the clashing fields
 * (GQ.9). A closure, as the refusal texts below: the strings file is read at
 * the call, not at the module's load. */
const FIGURE_LABEL: Record<FigureName, () => string> = {
  inFlight: () => t('settings-gateway-in-flight'),
  queueLength: () => t('settings-gateway-queue-length'),
  queueWait: () => t('settings-gateway-queue-wait'),
  bodySize: () => t('settings-gateway-body-size'),
  affinityTtl: () => t('settings-gateway-affinity-ttl'),
  keepaliveIdle: () => t('settings-gateway-keepalive-idle'),
  keepaliveInterval: () => t('settings-gateway-keepalive-interval'),
  keepaliveCount: () => t('settings-gateway-keepalive-count'),
  ...ofSwitch((s) => s.label),
}

/** Each limit's unit, for the clash line's value with its unit (GQ.9). A
 * closure, as the labels above. The seconds, the MiB and the min stay literals
 * (AGENTS.md: units are not strings); the keepalive count's unit is the word
 * `probes`, a string as `settings-gateway-unit-requests` is (77 KA.3). */
const FIGURE_UNIT: Record<FigureName, () => string> = {
  inFlight: () => t('settings-gateway-unit-requests'),
  queueLength: () => t('settings-gateway-unit-requests'),
  queueWait: () => 's',
  bodySize: () => 'MiB',
  affinityTtl: () => 'min',
  keepaliveIdle: () => 's',
  keepaliveInterval: () => 's',
  keepaliveCount: () => t('settings-gateway-unit-probes'),
  ...ofSwitch((s) => () => switchUnit(s)),
}

/** The area an error or a clash line lands in (GQ.6, GQ.9, 77 KA.7, KA.8,
 * KA.9): the Bind choice, the Port, the keepalive switch or one of the limits. */
type Area = 'bind' | 'port' | 'keepalive' | FigureName

/** A field's error under it (GQ.6): the text and the control it marks, `all`,
 * `port` or a row name for the Bind choice and the Port; a figure marks its
 * input, which the caller looks up by name. */
type FieldError = { text: string; invalid: string }

/** The server's refusal key of each limit's 422 and the text it reads (GQ.8,
 * 77 KA.8 for the three keepalive figures): the key without the `api-` prefix
 * the strings file adds. The switch's own refusal (`gateway-keepalive-invalid`)
 * is not a figure's and lands apart (77 KA.8). */
const FIGURE_REFUSAL: Record<
  string,
  { name: FigureName; text: (args: string[]) => string }
> = {
  'gateway-in-flight-invalid': {
    name: 'inFlight',
    text: (args) => t('api-gateway-in-flight-invalid', ...args),
  },
  'gateway-queue-length-invalid': {
    name: 'queueLength',
    text: (args) => t('api-gateway-queue-length-invalid', ...args),
  },
  'gateway-queue-wait-invalid': {
    name: 'queueWait',
    text: (args) => t('api-gateway-queue-wait-invalid', ...args),
  },
  'gateway-body-size-invalid': {
    name: 'bodySize',
    text: (args) => t('api-gateway-body-size-invalid', ...args),
  },
  'gateway-affinity-ttl-invalid': {
    name: 'affinityTtl',
    text: (args) => t('api-gateway-affinity-ttl-invalid', ...args),
  },
  'gateway-keepalive-idle-invalid': {
    name: 'keepaliveIdle',
    text: (args) => t('api-gateway-keepalive-idle-invalid', ...args),
  },
  'gateway-keepalive-interval-invalid': {
    name: 'keepaliveInterval',
    text: (args) => t('api-gateway-keepalive-interval-invalid', ...args),
  },
  'gateway-keepalive-count-invalid': {
    name: 'keepaliveCount',
    text: (args) => t('api-gateway-keepalive-count-invalid', ...args),
  },
}

/** True of a field that reads minutes while the file and the API carry whole
 * seconds: the stickiness (75 section 1) and some switching figures. */
function inMinutes(name: FigureName): boolean {
  return (
    name === 'affinityTtl' || (isSwitch(name) && SWITCH[name].unit === 'min')
  )
}

/** The seconds (or the count) one unit of the field stands for. */
function scale(name: FigureName): number {
  return inMinutes(name) ? 60 : 1
}

/** The field's text for a figure of the file or in use. A minutes field rounds
 * to the nearest minute, never below 1 (75 AT.3, AT.4), save for a 0 where the
 * field takes one (133.18). */
function figText(name: FigureName, value: number): string {
  if (!inMinutes(name)) return String(value)
  if (value === 0 && FIGURE_BOUNDS[name].min === 0) return '0'
  return String(Math.max(1, Math.round(value / 60)))
}

/** The text the input shows while the Default box ticks: the default
 * (133.14). */
function figShown(name: FigureName): string {
  return String(FIGURE_BOUNDS[name].def)
}

/** The clash line's value words of one limit (GQ.9): the fresh figure with
 * its unit. A minutes field reads its own unit (75 AT.8): whole minutes as
 * minutes, else the file's seconds. A line held as written (77 KA.1) reads as
 * written, a minutes field's seconds with it. */
function clashWords(name: FigureName, value: number | string): string {
  if (inMinutes(name))
    return typeof value === 'number' && value % 60 === 0
      ? `${value / 60} min`
      : `${value} s`
  return `${String(value)} ${FIGURE_UNIT[name]()}`
}

/** The control state a loaded figure reads: the box ticked and the input
 * showing what a tick shows when the file holds no line, else the box unticked
 * and the input filled with the line (GQ.2). A minutes field shows the line
 * rounded, the exact seconds a line under the field names while the field
 * stays clean (75 AT.4, 133.18). */
function figState(name: FigureName, f: Figure): FigureState {
  // A string value is a line the manager refuses, held as written
  // (77 KA.1): the field loads it unticked, as written, the save's
  // checks the one that says so.
  if (typeof f.value === 'string') return { ticked: false, text: f.value }
  return f.value === null
    ? { ticked: true, text: figShown(name) }
    : { ticked: false, text: figText(name, f.value) }
}

/** One limit dirty over a loaded control state (GQ.5): the box's tick
 * differs, or an unticked input holds another figure. The unticked figure
 * compares as a number, so `05` over a loaded `5` is clean (GQ5a review
 * S4); any other text is dirty, the save's checks say so (GQ.6). */
function figIsDirty(st: FigureState, base: FigureState): boolean {
  if (st.ticked !== base.ticked) return true
  if (st.ticked) return st.text !== base.text
  const text = st.text.trim()
  if (!/^\d+$/.test(text)) return true
  return Number(text) !== Number(base.text.trim())
}

/** The control state a loaded switch reads (77 KA.4): the Default box ticked
 * and "On" showing the state in use when the file holds no line, else the box
 * unticked and "On" over the line. */
function loadKa(s: KeepaliveSwitch): KeepaliveControl {
  return { ticked: s.value === null, on: s.value ?? s.effective }
}

/** The switch dirty over a loaded control state (77 KA.6): the box's tick
 * differs, or, unticked, "On" differs from the loaded "On". Ticked, the state
 * sent is not the box's: "On" shows the state in use either way. */
function kaIsDirty(st: KeepaliveControl, base: KeepaliveControl): boolean {
  if (st.ticked !== base.ticked) return true
  return !st.ticked && st.on !== base.on
}

/** The figure a control state reads for the memory line (GQ.3): the default
 * when the box is ticked, else the input's number when it is a whole
 * number within the bounds, null when it is not (the line then reads
 * incomplete). */
function figValue(
  st: FigureState,
  bounds: { min: number; max: number; def: number },
): number | null {
  if (st.ticked) return bounds.def
  const trimmed = st.text.trim()
  if (!/^\d+$/.test(trimmed)) return null
  const n = Number(trimmed)
  if (n < bounds.min || n > bounds.max) return null
  return n
}

/** The memory line's `{0}` (GQ.3): the product in MiB, written as MiB under
 * 1024, as GiB under 1 048 576, else as TiB, one decimal with a trailing `.0`
 * dropped. The figure and its unit join with a no-break space (68 GQ5b: the
 * pair never breaks across lines). The units stay in the code (AGENTS.md:
 * units are not strings). */
function memoryWords(mib: number): string {
  const rounded = (n: number): string => {
    const r = Math.round(n * 10) / 10
    return Number.isInteger(r) ? `${r}` : r.toFixed(1)
  }
  if (mib < 1024) return `${rounded(mib)}\u00a0MiB`
  if (mib < 1048576) return `${rounded(mib / 1024)}\u00a0GiB`
  return `${rounded(mib / 1048576)}\u00a0TiB`
}

/** The gateway row and the unit's state of a read: null when the body is not
 * one or the `gateway` row carries no figures. The write's own body is not read
 * (55 NS4c.6). */
function readBack(body: unknown): ReadBack | null {
  if (!isRecord(body) || !isRecord(body.settings)) return null
  const fields = bindFieldsOf(body.settings[SETTING_LISTEN])
  const unit = body.gateway
  const figures = figuresOf(body.settings[SETTING_GATEWAY])
  const row = body.settings[SETTING_GATEWAY]
  if (figures === null || !isRecord(row) || typeof row.revision !== 'string')
    return null
  const listen = body.settings[SETTING_LISTEN]
  const open =
    isRecord(unit) && typeof unit.open === 'string' ? unit.open : undefined
  return {
    bind: fields.bind,
    port: fields.port,
    revision: fields.revision,
    reason: reasonOf(body.settings[SETTING_LISTEN]),
    legacy: fields.legacy,
    figures,
    gatewayRevision: row.revision,
    state: isRecord(unit) && typeof unit.state === 'string' ? unit.state : '',
    effective:
      isRecord(listen) && typeof listen.effective === 'string'
        ? listen.effective
        : null,
    urls: fields.urls,
    ...(open === undefined ? {} : { open }),
  }
}

export function GatewayBindSection({
  saved: initial,
  figures: initialFigures,
  gatewayRevision: initialGatewayRevision,
  state,
  interfaces,
  rereadInterfaces,
  onSignedOut,
  onRenewed,
  onNotInstalled,
  onDirty,
  onAction,
  onSaved,
}: {
  /** The read's row: the saved bind, port and revision, the refusal and the
   * legacy literal. */
  saved: Saved
  /** The read's `gateway` row: the five limits and their figures in use. */
  figures: Figures
  /** The `gateway` row's revision: the `expected` of the one Save (GQ.5). */
  gatewayRevision: string
  /** The page's unit state (the Switch's, following the poll): the GQ.4 restart
   * note and the Save's verb follow it. */
  state: string
  /** The page's interface read: its state and its list (2.3). */
  interfaces: { read: 'pending' | 'ok' | 'failed'; list: BindInterface[] }
  /** The page reads the interfaces again (2.3, BC.10). */
  rereadInterfaces: () => void
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
  /** A 422 `gateway-not-installed` on the save (GQ.8): the page takes the
   * not-installed view, as the Switch's 422 does (58 GS.8). */
  onNotInstalled: () => void
  /** The section's unsaved changes, said to the app (GQ.5, 55 NS4c.3). */
  onDirty: (dirty: boolean) => void
  /** The section's write runs or ends (GQ.7, 59 GL.3): the page's poll waits
   * for it, as the keys card holds the poll (61 GK.11). */
  onAction: (running: boolean) => void
  /** The read after the section's write landed a row (GQ5a5 review D1, D2b,
   * GQ5a6 review): the 204's read-back, the 409's rebase read and the read
   * after a write that may have landed say the landed address and the read's
   * `open`, when it carries one, to the page, which follows them (the last
   * key's delete Notice, the keyless region). */
  onSaved: (landed: Landed) => void
}) {
  // The section's id: every control's id derives from it (GQ.1).
  const id = 'gateway-settings'
  const [saved, setSaved] = useState<Saved>(initial)
  const [gatewayRevision, setGatewayRevision] = useState(initialGatewayRevision)
  const [figures, setFigures] = useState<Figures>(initialFigures)
  const [figStates, setFigStates] = useState<Record<FigureName, FigureState>>(
    () => ({
      inFlight: figState('inFlight', initialFigures.inFlight),
      queueLength: figState('queueLength', initialFigures.queueLength),
      queueWait: figState('queueWait', initialFigures.queueWait),
      bodySize: figState('bodySize', initialFigures.bodySize),
      affinityTtl: figState('affinityTtl', initialFigures.affinityTtl),
      keepaliveIdle: figState('keepaliveIdle', initialFigures.keepaliveIdle),
      keepaliveInterval: figState(
        'keepaliveInterval',
        initialFigures.keepaliveInterval,
      ),
      keepaliveCount: figState('keepaliveCount', initialFigures.keepaliveCount),
      ...ofSwitch((_, name) => figState(name, initialFigures[name])),
    }),
  )
  // The keepalive switch's control state (77 KA.4): the Default box ticked or
  // not; ticked, "On" is disabled and shows the state in use, unticked "On"
  // is enabled over the state it holds. Loaded per KA.4 by loadKa: `value`
  // null or absent ticks the box, a boolean unticks it and is the state "On"
  // shows.
  const [ka, setKa] = useState<KeepaliveControl>(() =>
    loadKa(initialFigures.keepalive),
  )
  // The minutes fields' own edit flags (75 GW5f, narrowed by GW5g): such a
  // field reads minutes while the file may hold a line that is not a whole
  // number of minutes, so over such a line typing in the field is an edit
  // even when the typed number is the one the field showed, while ticking
  // and unticking the Default box is none. Set by typing alone (onFigText)
  // and dropped when a read becomes the base (applyBase, the 409 rebase):
  // the fresh line then reads as loaded.
  const [typed, setTyped] = useState<Partial<Record<FigureName, boolean>>>({})
  // The fold opens at arrival when one of its figures has a line (133.15);
  // after that the page only opens it (openFold), the person closes it.
  const [foldAtArrival] = useState(() =>
    SWITCH_NAMES.some(
      (name) => SWITCH[name].folded && initialFigures[name].value !== null,
    ),
  )
  const [mode, setMode] = useState<BindMode>(() => initialMode(initial.bind))
  const [checked, setChecked] = useState<string[]>(() => names(initial.bind))
  const [portText, setPortText] = useState(() =>
    initial.port === null ? '' : String(initial.port),
  )
  // The error under each field and the control it marks (2.2, BC.7, BC.10,
  // GQ.6, GQ.8): the page's checks mark every failing field at once and a
  // refusal lands under the field it names, so the marks are one map, not one.
  const [errors, setErrors] = useState<Partial<Record<Area, FieldError>>>({})
  // The public confirm group is open (BC.8): its verb sends, Cancel or Escape
  // closes it and returns the focus to Save.
  const [askOpen, setAskOpen] = useState(false)
  const [busy, setBusy] = useState(false)
  // The write's guard (68 GQ5a7 review D1, as InstanceAddress does for 66c's
  // D1): a ref, set at `submit`'s entry before its first await, so a second
  // press of the public confirm's verb (aria-disabled only while saving, its
  // click still landing) or of Save lands nowhere even before the busy
  // render; cleared in endSave, where the save ends on every path the
  // section stays on.
  const writing = useRef(false)
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<SectionAlert | null>(null)
  // The fresh row of a 409 (BC.10, GQ.9, 77 KA.9): which fields clashed, the
  // address as one field, the keepalive switch on its own and each limit on
  // its own; a clashed field shows its clash line while it is dirty.
  const [clash, setClash] = useState<{
    address: boolean
    ka: boolean
    figures: Partial<Record<FigureName, boolean>>
  } | null>(null)
  const ask = useSignInDialog(`${id}-sign-in`)
  // A "Read the interfaces again" click waits for the answer to land the focus
  // on the first enabled checkbox (BC.11).
  const refocus = useRef(false)
  // A re-read of the interfaces runs (66a review BC.11): the page's read state
  // says pending for the arrival read too, so the section tells the re-read
  // from it and the Read again button stays mounted and focused while its read
  // runs. The flag drops when the re-read answers, whatever it answers; the
  // render-phase adjustment reads the read's state, the page writing no flag
  // of its own.
  const [rereading, setRereading] = useState(false)
  const [prevRead, setPrevRead] = useState(interfaces.read)
  if (prevRead !== interfaces.read) {
    setPrevRead(interfaces.read)
    if (rereading && prevRead === 'pending') setRereading(false)
  }
  // The node's RAM in whole MiB (68 GQ.13), read once at the section's
  // arrival: the memory line compares its worst case with it. null while the
  // read is pending, and for good when it fails or answers anything but a
  // whole positive `ramMib` (the host's "no figure" is 0): the line then
  // stays plain. Nothing waits on the read: a cold manager's first GPU probe
  // takes its bound.
  const [ramMib, setRamMib] = useState<number | null>(null)

  const list = interfaces.read === 'ok' ? interfaces.list : null
  const canonical = canonicalBind(mode, checked, list)
  // Dirty is the Bind choice, the Port, the five limits, the keepalive switch
  // and its three figures (GQ.5, 75 AT.5, 77 KA.6): any control's state
  // differs from the state it loaded in.
  const addressDirty =
    canonical !== (saved.bind ?? '') || portText !== String(saved.port ?? '')
  /** A minutes field's line that is not a whole number of minutes, else
   * null. */
  const oddSeconds = (name: FigureName, f = figures[name]): number | null => {
    const line = f.value
    return inMinutes(name) && typeof line === 'number' && line % 60 !== 0
      ? line
      : null
  }
  /** One limit dirty: its box or its input differs from the loaded figure's
   * control state (GQ.5). A minutes field carries one more way (75 GW5f): over
   * a line that is not a whole number of minutes, an edit of the field stays
   * dirty even when the typed number is the one the field showed, the user
   * setting that many minutes rather than restoring the loaded state. The one
   * place the send's figure list consults as well (sentFigures). */
  const figDirty = (name: FigureName): boolean => {
    const edited = figIsDirty(figStates[name], figState(name, figures[name]))
    if (edited) return true
    return typed[name] === true && oddSeconds(name) !== null
  }
  /** The switch dirty (77 KA.6): its box or, unticked, "On" differs from the
   * loaded switch's control state. The one place the send's value consults as
   * well (submit). */
  const kaDirty = (): boolean => kaIsDirty(ka, loadKa(figures.keepalive))
  const dirty = addressDirty || kaDirty() || FIGURE_NAMES.some(figDirty)
  // Only switching figures dirty: the Save restarts nothing (133.21).
  const switchOnly =
    dirty &&
    !addressDirty &&
    !kaDirty() &&
    !FIGURE_NAMES.some((name) => !isSwitch(name) && figDirty(name))
  // The unsaved-changes guard (GQ.5): closing the tab asks while any control
  // of the section differs from its loaded state, and the app holds a nav
  // click behind its discard dialog (useDirtyReport, 55 NS4c.3).
  useWarnOnLeave(dirty)
  useDirtyReport(dirty, onDirty)
  // The control states as the last render left them (GQ5a review S2): a save
  // answers after its PUT, where the closure's figStates is the send's
  // snapshot; the 409 rebase reads this ref, so a value typed into the PUT
  // into a field the send saw clean is not overwritten.
  const figStatesLive = useRef(figStates)
  useEffect(() => {
    figStatesLive.current = figStates
  }, [figStates])
  // The address controls as the last render left them (GQ5a5 review D3b), as
  // figStatesLive: a mode, a tick or a port typed into the PUT stands, and
  // the 409 rebase takes the fresh row only into the controls untouched.
  const addressLive = useRef({ mode, checked, portText })
  useEffect(() => {
    addressLive.current = { mode, checked, portText }
  }, [mode, checked, portText])
  // The switch as the last render left it (77 KA.9, KA.11), as figStatesLive:
  // a tick or an "On" typed into the PUT stands, and the 409 rebase and the
  // read-back take the fresh row only into the control untouched.
  const kaLive = useRef(ka)
  useEffect(() => {
    kaLive.current = ka
  }, [ka])

  // The node's RAM (68 GQ.13): one read at the section's arrival, after the
  // page's settings read; the page's poll does not read it. A failed read
  // says nothing of its own and blocks nothing; a 401 or 403 of it ends the
  // session as the poll's does (GQ.10).
  useEffect(() => {
    let live = true
    const readRam = async () => {
      let reply: Reply
      try {
        reply = await call('/api/node/devices')
      } catch {
        return
      }
      if (!live) return
      if (sessionEnded(reply)) {
        onSignedOut('ended')
        return
      }
      if (sessionRevoked(reply)) {
        onSignedOut('revoked')
        return
      }
      const ram = isRecord(reply.body) ? reply.body.ramMib : undefined
      if (typeof ram === 'number' && Number.isInteger(ram) && ram > 0)
        setRamMib(ram)
    }
    void readRam()
    return () => {
      live = false
    }
  }, [onSignedOut])

  // The rows of the list for the state the read is in (2.3): a pending or
  // failed read keeps the saved and the ticked names with no line, so the rows
  // stay mounted over it and a refusal's marked box keeps the focus (66a review
  // BC.10, BC.11).
  const savedNames = names(saved.bind)
  const rows =
    interfaces.read === 'ok'
      ? listedRows(interfaces.list, savedNames)
      : pendingRows(savedNames, checked)

  // After a "Read again" the answer lands the focus on the first enabled
  // checkbox, the All radio when none is (BC.11, 2.3).
  useEffect(() => {
    if (interfaces.read !== 'ok' || !refocus.current) return
    refocus.current = false
    // The first row is the localhost row at index 0 in every read state (2.3);
    // the ids take the index, not the name (brief 66 review D2).
    const target = mode === 'all' ? `${id}-mode-all` : `${id}-box-0`
    document.getElementById(target)?.focus()
  }, [interfaces.read, interfaces.list, id, mode, rows, checked])

  /** An edit of the choice or the port: the field errors go, an edit that
   * makes the section clean silently drops an alert that has no button (55
   * NS4c.8) and the clash line (NS4c.9), and an open confirm group closes
   * silently while no write runs (2.2, BC.8). `next` is the state the edit
   * brings, for the clean check; the focus stays where it is. */
  const edit = (next: {
    mode?: BindMode
    checked?: string[]
    port?: string
  }) => {
    setErrors({})
    const nextMode = next.mode ?? mode
    const nextChecked = next.checked ?? checked
    const nextPort = next.port ?? portText
    const clean =
      canonicalBind(nextMode, nextChecked, list) === (saved.bind ?? '') &&
      nextPort === String(saved.port ?? '') &&
      !kaDirty() &&
      !FIGURE_NAMES.some(figDirty)
    if (clean) {
      setAlert((a) => (a !== null && !a.signIn ? null : a))
      setClash(null)
    }
    if (askOpen && !busy) setAskOpen(false)
  }

  const onMode = (next: BindMode) => {
    edit({ mode: next })
    setMode(next)
  }

  const onToggle = (name: string, on: boolean) => {
    const next = on ? [...checked, name] : checked.filter((one) => one !== name)
    edit({ checked: next })
    setChecked(next)
  }

  const onPort = (text: string) => {
    edit({ port: text })
    setPortText(text)
  }

  /** An edit of a limit (GQ.2), as an edit of the address (BC.8): its error
   * goes and an open confirm group closes silently while no write runs. */
  const editFig = (name: FigureName) => {
    setErrors((prev) => {
      if (prev[name] === undefined) return prev
      const rest = { ...prev }
      delete rest[name]
      return rest
    })
    if (askOpen && !busy) setAskOpen(false)
  }

  /** Ticking a limit's Default box shows the default and disables the input
   * (133.14); unticking it enables the input over the text it held before the
   * tick (GQ.2), the default for a field loaded on it. */
  const onFigTick = (name: FigureName, ticked: boolean) => {
    editFig(name)
    setFigStates((prev) => ({
      ...prev,
      [name]: ticked
        ? { ticked: true, text: figShown(name), held: prev[name].text }
        : { ticked: false, text: prev[name].held ?? prev[name].text },
    }))
  }

  const onFigText = (name: FigureName, text: string) => {
    editFig(name)
    setTyped((prev) => ({ ...prev, [name]: true }))
    setFigStates((prev) => ({ ...prev, [name]: { ticked: false, text } }))
  }

  /** An edit of the keepalive switch (77 KA.6), as an edit of a limit
   * (editFig): its error goes and an open confirm group closes silently while
   * no write runs. */
  const editKa = () => {
    setErrors((prev) => {
      if (prev.keepalive === undefined) return prev
      const rest = { ...prev }
      delete rest.keepalive
      return rest
    })
    if (askOpen && !busy) setAskOpen(false)
  }

  /** The keepalive switch's Default box (77 KA.4): ticked, "On" is disabled
   * and shows the state in use; unticked, "On" is enabled and resets to the
   * state in use, the state it showed while the box ticked, so KA.4's "keeps
   * On as it showed" holds. */
  const onKaBox = (ticked: boolean) => {
    editKa()
    setKa((prev) => ({
      ticked,
      on: ticked ? prev.on : figures.keepalive.effective,
    }))
  }

  /** The keepalive switch's "On" checkbox (77 KA.4): enabled only while the
   * Default box is unticked. */
  const onKaOn = (on: boolean) => {
    editKa()
    setKa((prev) => ({ ...prev, on }))
  }

  // The memory line (GQ.3): the product of the in-flight and body size figures,
  // or the incomplete line while either does not hold a whole number in its
  // bounds. The no-queue line shows only while the queue length holds 0.
  const inFlightFigure = figValue(figStates.inFlight, FIGURE_BOUNDS.inFlight)
  const bodySizeFigure = figValue(figStates.bodySize, FIGURE_BOUNDS.bodySize)
  const memoryComplete = inFlightFigure !== null && bodySizeFigure !== null
  const queueOff =
    !figStates.queueLength.ticked && figStates.queueLength.text.trim() === '0'
  // Past the node's RAM (68 GQ.13): the worst case, the product of the two
  // figures in MiB, strictly greater than the RAM the arrival read kept.
  // Equal is under, the plain line. The figures and the RAM narrow together
  // here; null keeps the plain line: no RAM read, an incomplete figure, or a
  // product at or under the RAM.
  const overRam =
    ramMib !== null &&
    inFlightFigure !== null &&
    bodySizeFigure !== null &&
    inFlightFigure * bodySizeFigure > ramMib
      ? { inFlight: inFlightFigure, bodySize: bodySizeFigure, ram: ramMib }
      : null

  // A minutes field's exact line (75 AT.4, 133.18): the file's seconds while
  // its line is not a whole number of minutes and the control is at the loaded
  // state, the minutes the field shows rounding it. Null when the line is
  // whole minutes or absent, or the field is dirty: a Save of other fields
  // then keeps the file's seconds and the line stays away while the edit
  // stands.
  const exactSeconds = (name: FigureName): number | null =>
    figDirty(name) ? null : oddSeconds(name)
  const ttlExact = exactSeconds('affinityTtl')

  // The short-wait Notice (133.25), in seconds: what a Save of the fields as
  // they stand would leave in use, a ticked box being the default.
  const switchSeconds = (name: SwitchName): number | null => {
    const st = figStates[name]
    if (st.ticked) return SWITCH[name].def * scale(name)
    const line = figures[name].value
    if (typeof line === 'number' && !figDirty(name)) return line
    const n = figValue(st, FIGURE_BOUNDS[name])
    return n === null ? null : n * scale(name)
  }
  const [stay, idle, wait] = SHORT_WAIT.map(switchSeconds)
  const longer =
    stay == null || idle == null || wait == null
      ? []
      : SHORT_WAIT.filter((_, i) => [stay, idle][i]! > wait)

  // The GQ.4 restart note and the Save's verb follow the unit's state.
  const running =
    state === 'active' || state === 'activating' || state === 'reloading'

  // The page's keepalive state (77 KA.5): the state in use while the Default
  // box ticks, else the "On" checkbox's state. While it is off the three
  // figures render disabled, keeping the state and text they hold.
  const keepaliveOn = ka.ticked ? figures.keepalive.effective : ka.on

  // The derived keepalive line (77 KA.10): the seconds to notice a vanished
  // peer, idle + interval x count while keepalive is on and the three figures
  // are readable (figValue's rule: ticked, the default; unticked, a
  // whole number within the bounds). The incomplete line while a figure is not
  // readable, the off line while keepalive is off. It follows typing, as the
  // memory line does.
  const kaIdleFigure = figValue(
    figStates.keepaliveIdle,
    FIGURE_BOUNDS.keepaliveIdle,
  )
  const kaIntervalFigure = figValue(
    figStates.keepaliveInterval,
    FIGURE_BOUNDS.keepaliveInterval,
  )
  const kaCountFigure = figValue(
    figStates.keepaliveCount,
    FIGURE_BOUNDS.keepaliveCount,
  )
  const kaTimeText = !keepaliveOn
    ? t('settings-gateway-keepalive-time-off')
    : kaIdleFigure !== null &&
        kaIntervalFigure !== null &&
        kaCountFigure !== null
      ? t(
          'settings-gateway-keepalive-time',
          String(kaIdleFigure + kaIntervalFigure * kaCountFigure),
        )
      : t('settings-gateway-keepalive-time-incomplete')

  // The marks the switch's two checkboxes carry (77 KA.7, KA.8, DESIGN.md
  // Error): the switch's own error on "On" while it is enabled, else on the
  // Default box while it ticks; a disabled keepalive figure's error id on
  // "On" after its own descriptions, the switch speaking for the field it
  // enables. The switch is never marked for another field's error, which
  // stays on that field's input.
  const kaOwnError = errors.keepalive !== undefined && !ka.ticked
  const kaOnDesc = [
    ...(kaOwnError ? [`${id}-keepalive-error`] : []),
    ...(!keepaliveOn
      ? KA_FIGURES.filter((name) => errors[name] !== undefined).map(
          (name) => `${id}-${FIGURE_IDS[name]}-error`,
        )
      : []),
  ].join(' ')

  /** The element a marked control is: `all` the All radio, `port` the port
   * input, any other name the row's checkbox, looked up by name in the rows
   * (the ids take the row's index, brief 66 review D2). */
  const markEl = (invalid: string): HTMLElement | null => {
    if (invalid === 'all') return document.getElementById(`${id}-mode-all`)
    if (invalid === 'port') return document.getElementById(`${id}-port-control`)
    const index = rows.findIndex((one) => one.name === invalid)
    return index === -1 ? null : document.getElementById(`${id}-box-${index}`)
  }

  /** A failure with no field: the focus rests on the section's Save button and
   * the button is scrolled into view (66b review2, 66e, 66b-r3.3). */
  const focusSave = () => {
    const save = document.getElementById(`${id}-save`)
    save?.focus()
    save?.scrollIntoView?.({ block: 'nearest' })
  }

  /** The switch control a focus or a mark lands on (77 KA.7, KA.8, DESIGN.md
   * Error): "On" while the Default box is unticked and it is enabled, else
   * the Default box, which is the field's control then. */
  const kaMark = (): HTMLElement | null =>
    document.getElementById(
      ka.ticked ? `${id}-keepalive-box` : `${id}-keepalive-control`,
    )

  /** Opens the fold when one of `names` is in it, before a focus moves to a
   * field (133.16). */
  const openFold = (names: string[]) => {
    if (!names.some((name) => isSwitch(name) && SWITCH[name].folded)) return
    const fold = document.getElementById(`${id}-switch-more`)
    if (fold !== null) (fold as HTMLDetailsElement).open = true
  }

  /** A read's rows become the base: the listen row, the `gateway` row's
   * revision and the five limits, without touching the controls (55 NS4c.8's
   * read again: the values the user typed stay on screen). */
  const applyBase = (fresh: ReadBack) => {
    setSaved({
      bind: fresh.bind,
      port: fresh.port,
      revision: fresh.revision,
      reason: fresh.reason,
      legacy: fresh.legacy,
    })
    setGatewayRevision(fresh.gatewayRevision)
    setFigures(fresh.figures)
    // The read becomes the base: the minutes fields' edit flags drop with it,
    // the fresh line reading as loaded (75 GW5f).
    setTyped({})
  }

  /** A read after a 204 becomes the base and the controls (GQ.7: the section
   * turns clean over the values the write landed). A figure typed into while
   * the write ran keeps what is typed (GQ5a5 review D3a): the fresh control
   * state lands only where the live state is still what the send saw, read
   * from figStatesLive as the 409 rebase reads it. */
  const applyRead = (fresh: ReadBack) => {
    applyBase(fresh)
    const live = figStatesLive.current
    const next = { ...live }
    for (const name of FIGURE_NAMES)
      if (!figIsDirty(live[name], figStates[name]))
        next[name] = figState(name, fresh.figures[name])
    setFigStates(next)
    // The switch as the figures (77 KA.11): the fresh state lands unless the
    // user moved the control during the write (kaLive, as figStatesLive).
    if (!kaIsDirty(kaLive.current, ka)) setKa(loadKa(fresh.figures.keepalive))
  }

  /** A best-effort read after a write that may have landed: the fresh row
   * becomes the base, the controls keep the values the user left (GQ.10).
   * The page follows the fresh row as the 204's read-back and the 409's
   * rebase say it (GQ5a6 review D1, D2). */
  const rereadSaved = async () => {
    try {
      const read = await call('/api/settings')
      if (read.ok) {
        const fresh = readBack(read.body)
        if (fresh !== null) {
          applyBase(fresh)
          onSaved(fresh)
        }
      }
    } catch {
      // The base stays as it is.
    }
  }

  /** The base a landed write makes of the five limits and the keepalive
   * switch (GQ.7, GQ.10, GQ5a review S1, 77 KA.6): each figure the write sent
   * becomes the base as the file now holds it, a null as the line it removed
   * with the default in use, a number as the line it wrote; the others keep their loaded base. The controls keep what the
   * user typed, so the section is not dirty on what it wrote. */
  const sentBase = (sent: Record<string, unknown>): Figures => {
    const out: Figures = { ...figures }
    for (const name of FIGURE_NAMES) {
      if (!(name in sent)) continue
      const member = sent[name]
      if (member === null)
        out[name] = {
          value: null,
          // In the file's unit: a minutes field's file holds seconds (75
          // section 1).
          effective: FIGURE_BOUNDS[name].def * scale(name),
        }
      else if (typeof member === 'number')
        out[name] = { value: member, effective: member }
    }
    // The switch as the figures (77 KA.6): the line the write sent becomes the
    // base as the file now holds it, a null as the line it removed.
    if ('keepalive' in sent) {
      const member = sent.keepalive
      if (member === null)
        out.keepalive = { value: null, effective: figures.keepalive.effective }
      else if (typeof member === 'boolean')
        out.keepalive = { value: member, effective: member }
    }
    return out
  }

  /** The save ends at every exit (GQ.7): the section's busy goes and the
   * page's poll resumes 5 s later (59 GL.3). A revoked session leaves the
   * page without it, as the keys card's does (61 GK.11). */
  const endSave = () => {
    writing.current = false
    setBusy(false)
    onAction(false)
  }

  /** One failure of the write (BC.10, GQ.8, GQ.10): the 422 refusal under the
   * field its key names, the 409 rebase on the fresh line, or the section's
   * alert. `sent` is the value the write sent, for the base a landed write
   * makes (GQ.10, GQ5a review S1). */
  const fail = async (
    reply: Reply,
    port: number,
    sent: Record<string, unknown>,
  ) => {
    if (sessionEnded(reply)) {
      setAlert({ text: t('session-ended-retry'), signIn: true, error: true })
      endSave()
      return
    }
    if (sessionRevoked(reply)) {
      onSignedOut('revoked')
      return
    }
    if (reply.status === 409) {
      setStatus(t('save-rebasing'))
      let fresh: ReadBack | null = null
      try {
        const read = await call('/api/settings')
        if (read.ok) fresh = readBack(read.body)
      } catch {
        fresh = null
      }
      if (fresh === null) {
        setAlert({
          text: t('settings-rebase-failed'),
          signIn: false,
          error: true,
        })
        endSave()
        return
      }
      // The user's edits stay; the fresh rows become the base (GQ.9). A field
      // the user edited whose fresh value differs from both the old base and
      // the user's value clashes; a field the user did not edit takes the
      // fresh value silently. The control states are read as the last render
      // left them (figStatesLive, GQ5a review S2): a value typed into the PUT
      // into a field the send saw clean stands, not the fresh value.
      const landed = fresh
      const clashAddress =
        addressDirty &&
        (landed.bind !== saved.bind || landed.port !== saved.port) &&
        !(
          canonical === (landed.bind ?? '') &&
          portText === String(landed.port ?? '')
        )
      const clashFigures: FigureName[] = []
      const live = figStatesLive.current
      const nextFigStates = { ...live }
      const standing: FigureName[] = []
      for (const name of FIGURE_NAMES) {
        const st = figStates[name]
        const now = live[name]
        const editedAtSend = figDirty(name)
        if (!editedAtSend && !figIsDirty(now, st)) {
          // The field kept the send's state and was not typed into during
          // the PUT: it takes the fresh value silently (GQ.9).
          nextFigStates[name] = figState(name, landed.figures[name])
          continue
        }
        standing.push(name)
        // The user's state stands, the send's edit or a value typed into the
        // PUT. Edited at the send, it clashes when the fresh line differs
        // from both the old line and the user's figure (GQ.9). The user's
        // figure joins the comparison in the file's unit: a minutes field's
        // lines are seconds (75 section 1).
        if (editedAtSend) {
          const freshLine = landed.figures[name].value
          const userLine = now.ticked
            ? null
            : Number(now.text.trim()) * scale(name)
          if (freshLine !== figures[name].value && freshLine !== userLine)
            clashFigures.push(name)
        }
      }
      // The switch as a figure (77 KA.9), read from kaLive as the figures'
      // from figStatesLive: edited at the send, it clashes when the fresh
      // line differs from both the old line and the user's state; else the
      // user's state stands, and one the send found clean takes the fresh
      // state silently, the three figures following its disabled state.
      const kaEditedAtSend = kaIsDirty(ka, loadKa(figures.keepalive))
      const liveKa = kaLive.current
      let clashKa = false
      let nextKa = liveKa
      if (!kaEditedAtSend && !kaIsDirty(liveKa, ka)) {
        nextKa = loadKa(landed.figures.keepalive)
      } else if (kaEditedAtSend) {
        const freshLine = landed.figures.keepalive.value
        const userLine = liveKa.ticked ? null : liveKa.on
        if (freshLine !== figures.keepalive.value && freshLine !== userLine)
          clashKa = true
      }
      // The address controls take the fresh row only where the PUT found
      // them untouched (GQ5a5 review D3b): a mode, a tick or a port typed
      // into the write stands, read from the live ref as the figures'.
      const liveAddress = addressLive.current
      if (!addressDirty) {
        if (liveAddress.mode === mode) setMode(initialMode(landed.bind))
        if (
          liveAddress.checked.length === checked.length &&
          liveAddress.checked.every((one) => checked.includes(one))
        )
          setChecked(names(landed.bind))
        if (liveAddress.portText === portText)
          setPortText(landed.port === null ? '' : String(landed.port))
      }
      setSaved({
        bind: landed.bind,
        port: landed.port,
        revision: landed.revision,
        reason: landed.reason,
        legacy: landed.legacy,
      })
      setGatewayRevision(landed.gatewayRevision)
      setFigures(landed.figures)
      // The fresh figures are the base: a minutes field that took one drops
      // its edit flag, the fresh line reading as loaded (75 GW5f); one whose
      // typed state stands keeps it (133.18, .24).
      setTyped((prev) =>
        Object.fromEntries(standing.map((name) => [name, prev[name]])),
      )
      setFigStates(nextFigStates)
      setKa(nextKa)
      if (clashAddress || clashKa || clashFigures.length > 0) {
        const labels: string[] = []
        if (clashAddress) labels.push(t('bind-legend'))
        if (clashKa) labels.push(t('settings-gateway-keepalive'))
        for (const name of clashFigures) labels.push(FIGURE_LABEL[name]())
        const flags: Partial<Record<FigureName, boolean>> = {}
        for (const name of clashFigures) flags[name] = true
        setClash({ address: clashAddress, ka: clashKa, figures: flags })
        flushSync(() => {
          setAlert({
            text: t('save-rebased-clash', labels.join(', ')),
            signIn: false,
            error: false,
          })
          setStatus('')
        })
        // The words are in the DOM before the focus lands (55 NS4c.7): the
        // first clashing field's first control, the address before the
        // limits, the switch's control when only it clashes (77 KA.9).
        if (clashAddress) {
          document.getElementById(`${id}-mode-all`)?.focus()
        } else if (clashFigures.length > 0) {
          openFold(clashFigures)
          document
            .getElementById(`${id}-${FIGURE_IDS[clashFigures[0]!]}-control`)
            ?.focus()
        } else {
          document
            .getElementById(
              nextKa.ticked ? `${id}-keepalive-box` : `${id}-keepalive-control`,
            )
            ?.focus()
        }
      } else {
        setClash(null)
        const stillDirty =
          addressDirty ||
          kaIsDirty(nextKa, loadKa(landed.figures.keepalive)) ||
          FIGURE_NAMES.some((name) =>
            figIsDirty(
              nextFigStates[name]!,
              figState(name, landed.figures[name]),
            ),
          ) ||
          standing.some(
            (name) =>
              typed[name] === true &&
              oddSeconds(name, landed.figures[name]) !== null,
          )
        // Nothing clashes: the user's kept edits decide whether anything is
        // left to save (55 NS4c.9's clean line).
        setStatus(stillDirty ? '' : t('save-rebased-clean'))
      }
      // The page follows the fresh row the rebase took (GQ5a5 review D1,
      // D2b): the saved address and the read's `open`.
      onSaved(landed)
      endSave()
      return
    }
    const refusal = apiError(reply.body)
    const key = refusal?.key ?? ''
    const args = refusal?.args ?? []
    if (reply.status === 422) {
      // The gateway was removed while the page was shown (GQ.8, 58 GS.8): the
      // page takes the not-installed view.
      if (key === 'gateway-not-installed') {
        onNotInstalled()
        endSave()
        return
      }
      // The switch's own refusal (77 KA.8, not reachable from the page, which
      // sends only booleans): under the switch field, the marks and the focus
      // on "On" while it is enabled, else on the Default box (DESIGN.md
      // Error).
      if (key === 'gateway-keepalive-invalid') {
        flushSync(() =>
          setErrors({
            keepalive: {
              text: t('api-gateway-keepalive-invalid', ...args),
              invalid: '',
            },
          }),
        )
        kaMark()?.focus()
        endSave()
        return
      }
      // A switching figure's refusal (133.23): `[member, lowest, highest,
      // given]`, said in the server's seconds, under the member's field; a
      // member the page does not know is the section's alert.
      if (key === 'gateway-switch-invalid') {
        const [member = '', ...figuresSaid] = args
        if (!isSwitch(member)) {
          setAlert({
            text: t('api-other', key),
            signIn: false,
            error: true,
          })
          focusSave()
          endSave()
          return
        }
        const unit =
          SWITCH[member].unit === 'requests' ? switchUnit(SWITCH[member]) : 's'
        flushSync(() =>
          setErrors({
            [member]: {
              text: t(
                'api-gateway-switch-invalid',
                ...figuresSaid.map((one) => `${one} ${unit}`),
              ),
              invalid: '',
            },
          }),
        )
        openFold([member])
        document.getElementById(`${id}-${SWITCH[member].id}-control`)?.focus()
        endSave()
        return
      }
      // A limit's refusal lands under that limit (GQ.8). A keepalive figure
      // of a field keepalive off keeps its marks on the input and moves the
      // focus to the switch that enables it (77 KA.7, KA.8).
      const fig = FIGURE_REFUSAL[key]
      if (fig !== undefined) {
        const next: Partial<Record<Area, FieldError>> = {
          [fig.name]: { text: fig.text(args), invalid: '' },
        }
        flushSync(() => setErrors(next))
        if (isKaFigure(fig.name) && !keepaliveOn) kaMark()?.focus()
        else
          document
            .getElementById(`gateway-settings-${FIGURE_IDS[fig.name]}-control`)
            ?.focus()
        endSave()
        return
      }
      const field =
        isRecord(reply.body) && typeof reply.body.field === 'string'
          ? reply.body.field
          : ''
      // A 422 with no field is the section's alert (GQ.8).
      if (field === '') {
        setAlert({
          text:
            key === 'gateway-setting-invalid'
              ? t('api-gateway-setting-invalid')
              : t('api-other', key),
          signIn: false,
          error: true,
        })
        focusSave()
        endSave()
        return
      }
      // A refusal with a key the page has no text for lands under its `field`
      // with api-other (GQ.8): a limit's field takes its input.
      if ((FIGURE_NAMES as string[]).includes(field)) {
        const name = field as FigureName
        const next: Partial<Record<Area, FieldError>> = {
          [name]: { text: t('api-other', key), invalid: '' },
        }
        flushSync(() => setErrors(next))
        openFold([name])
        document.getElementById(`${id}-${FIGURE_IDS[name]}-control`)?.focus()
        endSave()
        return
      }
      const next = refusal422(key, args, port)
      if (next.area === 'bind')
        // The bind refusals mark the ticked box the refusal names when the
        // save ticked it (66b review BC.10), else the ticked box the save
        // added or the first ticked box, the All radio under All interfaces
        // (BC.10, 66a review, 66a review D1).
        next.invalid = refusalMark(args, mode, rows, checked, savedNames)
      // The words are in the DOM and the control marked before the focus
      // lands (55 NS4c.7).
      const marks: Partial<Record<Area, FieldError>> = {
        [next.area]: { text: next.text, invalid: next.invalid },
      }
      flushSync(() => setErrors(marks))
      markEl(next.invalid)?.focus()
      if (next.area === 'bind') {
        // Then the list is read again (BC.10): the focus lands first, and the
        // rows stay mounted over the re-read, so the marked box keeps it
        // (66a review BC.10).
        rereadInterfaces()
      }
      endSave()
      return
    }
    let text: string
    let reread = false
    switch (key) {
      case 'client-unavailable':
        text = t('api-client-unavailable')
        break
      case 'client-timeout':
        // The write may have landed: the section reads again (55 NS4c.8).
        text = t('write-timeout')
        reread = true
        break
      case 'client-service-failed':
        // The file was written; the gateway's restart failed (55 NS4c.8):
        // the sent values become the base (GQ5a review S1), the row read
        // again.
        text = t('settings-gateway-restart-failed')
        setSaved((prev) => ({ ...prev, bind: canonical, port }))
        setFigures(sentBase(sent))
        reread = true
        break
      default:
        text = t('request-failed')
    }
    setAlert({ text, signIn: false, error: true })
    // The failure has no field: the focus rests on the section's Save button,
    // scrolled into view (66b review2, 66e, 66b-r3.3).
    focusSave()
    if (reread) await rereadSaved()
    endSave()
  }

  /** A sign-in in the alert's dialog: the page stays only for the same user;
   * the alert goes and the focus returns to the Save (55 NS4c.8). */
  const signedIn = (session: Session) => {
    if (!onRenewed(session)) return
    setAlert(null)
    ask.close(`${id}-save`)
  }

  /** The figure members of the one Save's `value` (GQ.5): a figure whose box
   * ticks now while the file held a line as null; a figure unticked that the
   * file left at the default or holds another number, as its number; a figure
   * at its loaded state not at all. The stickiness (75 AT.4, AT.5) joins only
   * when its control differs from the loaded state, and then as whole seconds
   * (`minutes x 60`): a clean odd line stays as the file holds it. The save's
   * checks have run: every unticked box holds a whole number within its bounds. */
  const sentFigures = (): Partial<Record<FigureName, number | null>> => {
    const out: Partial<Record<FigureName, number | null>> = {}
    for (const name of FIGURE_NAMES) {
      const st = figStates[name]
      const line = figures[name].value
      if (st.ticked) {
        if (line !== null) out[name] = null
      } else if (inMinutes(name)) {
        // The input reads minutes, the file holds seconds (75 section 1): the
        // numbers of the two never compare, so the figure goes only when the
        // control is dirty (figDirty, which carries the minutes fields' own
        // edit way over a line that is not whole minutes, 75 GW5f), as seconds.
        if (figDirty(name)) out[name] = Number(st.text.trim()) * 60
      } else {
        const n = Number(st.text.trim())
        if (line === null || n !== line) out[name] = n
      }
    }
    return out
  }

  /** The one PUT (GQ.5), then the answer: the group closed before the outcome
   * renders, a 204 reads the settings again and says the restart or the stop
   * (BC.9, GQ.7). The value holds only what changed: the address when either
   * of its controls did, and the figures that moved (GQ.5). */
  const submit = async () => {
    // 68 GQ5a7 review D1: the guard is set here, synchronously, so the verb
    // of an open confirm group (or Save) sends one PUT however often it is
    // pressed; endSave clears it when the save ends.
    if (writing.current) return
    writing.current = true
    const port = Number(portText.trim())
    const value: Record<string, unknown> = {}
    if (addressDirty) {
      value.bind = canonical
      value.port = port
    }
    Object.assign(value, sentFigures())
    // The switch (77 KA.6): only when dirty, null when the box is now ticked
    // over a loaded line, else the JSON boolean it holds.
    if (kaDirty()) value.keepalive = ka.ticked ? null : ka.on
    setBusy(true)
    setStatus(t('save-saving'))
    // The page's poll waits for the write (GQ.7, 59 GL.3), as the keys card
    // holds it (61 GK.11).
    onAction(true)
    let reply
    try {
      reply = await call('/api/settings/gateway', {
        method: 'PUT',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ value, expected: gatewayRevision }),
      })
    } catch {
      // A network failure or the time limit (55 NS4c.8). The failure has no
      // field: the focus rests on the section's Save button, scrolled into
      // view (66b review2, 66e, 66b-r3.3).
      flushSync(() => setAskOpen(false))
      endSave()
      setStatus('')
      setAlert({ text: t('request-failed'), signIn: false, error: true })
      focusSave()
      return
    }
    flushSync(() => setAskOpen(false))
    if (!reply.ok) {
      setStatus('')
      await fail(reply, port, value)
      return
    }
    setClash(null)
    let fresh: ReadBack | null = null
    try {
      const read = await call('/api/settings')
      if (read.ok) fresh = readBack(read.body)
    } catch {
      fresh = null
    }
    const landed = fresh
    if (landed === null) {
      // The write landed but the read did not answer: the sent value becomes
      // the base and the row is read again, so the next save carries a fresh
      // revision instead of the stale one (brief 66 review). The sent figures
      // become the base too, so the section is not dirty on what it wrote
      // (GQ5a review S1).
      setSaved((prev) => ({ ...prev, bind: canonical, port }))
      setFigures(sentBase(value))
      setStatus(t('save-saved'))
      await rereadSaved()
    } else {
      // The read becomes the base: the section turns clean (GQ.7). The fresh
      // row carries no legacy literal once the save converted it.
      applyRead(landed)
      // The page follows the landed row (GQ5a5 review D1, D2b): the saved
      // address and the read's `open`.
      onSaved(landed)
      setStatus(
        landed.state === 'active' ||
          landed.state === 'activating' ||
          landed.state === 'reloading'
          ? Object.keys(value).every(isSwitch)
            ? t('settings-gateway-switch-saved')
            : t('settings-gateway-settings-saved-restarting')
          : t('settings-gateway-settings-saved-stopped'),
      )
    }
    endSave()
  }

  /** Save on a dirty section (BC.6 to BC.8, GQ.5, GQ.6): the page's checks in
   * page order, every failing field marked at once, the focus on the first
   * failing control, the section's alert saying save-invalid and nothing sent;
   * then the public confirm or the write. */
  const save = () => {
    if (busy || !dirty) return
    const next: Partial<Record<Area, FieldError>> = {}
    if (mode === 'none') {
      next.bind = { text: t('bind-error-choose'), invalid: 'all' }
    } else if (mode === 'only' && checked.length === 0) {
      next.bind = { text: t('bind-error-none'), invalid: 'localhost' }
    }
    const trimmed = portText.trim()
    if (trimmed === '') {
      next.port = { text: t('field-error-required'), invalid: 'port' }
    } else {
      const port = Number(trimmed)
      if (
        !/^\d+$/.test(trimmed) ||
        !Number.isInteger(port) ||
        port < 1 ||
        port > 65535
      ) {
        next.port = { text: t('field-error-port'), invalid: 'port' }
      }
    }
    // The five limits (GQ.6, 75 AT.6): an unticked empty box takes the
    // required error, any other text that is not a whole number within the
    // bounds takes the number error with the bounds.
    for (const name of FIGURE_NAMES) {
      const st = figStates[name]
      if (st.ticked) continue
      const text = st.text.trim()
      const bounds = FIGURE_BOUNDS[name]
      if (text === '') {
        next[name] = { text: t('field-error-required'), invalid: '' }
      } else if (
        !/^\d+$/.test(text) ||
        Number(text) < bounds.min ||
        Number(text) > bounds.max
      ) {
        next[name] = {
          text: t('field-error-number', String(bounds.min), String(bounds.max)),
          invalid: '',
        }
      }
    }
    const failed = Object.keys(next) as Area[]
    if (failed.length > 0) {
      flushSync(() => {
        setErrors(next)
        setAlert({ text: t('save-invalid'), signIn: false, error: true })
      })
      openFold(failed)
      // The focus goes to the first failing control in page order (GQ.6): the
      // checks ran in that order, so the first key is the first. A keepalive
      // figure disabled by keepalive off keeps its marks on the input and
      // moves the focus to the switch that enables it (77 KA.7).
      const first = failed[0]!
      const marked =
        first === 'bind' || first === 'port'
          ? markEl(next[first]!.invalid)
          : isKaFigure(first) && !keepaliveOn
            ? kaMark()
            : first === 'keepalive'
              ? kaMark()
              : document.getElementById(`${id}-${FIGURE_IDS[first]}-control`)
      marked?.focus()
      return
    }
    setErrors({})
    setAlert(null)
    // No public check is possible while the list is unread (2.3).
    const pubs =
      interfaces.read === 'ok'
        ? publicAddresses(mode, checked, interfaces.list)
        : []
    // Only a changed Bind or Port asks (133.26).
    if (addressDirty && pubs.length > 0) {
      setAskOpen(true)
      return
    }
    void submit()
  }

  /** Cancel or Escape on the open group: it closes and the focus returns to
   * Save (BC.8). A write in flight keeps it (WA.5). */
  const closeAsk = () => {
    if (busy) return
    flushSync(() => setAskOpen(false))
    document.getElementById(`${id}-save`)?.focus()
  }

  /** "Use this value" on the address clash line (BC.10, GQ.9, 55 NS4c.9): the
   * choice and the port take the fresh row (the base already holds it), the
   * line's flag and the alert go, the focus on the Port input. */
  const takeClash = () => {
    if (clash === null || !clash.address) return
    flushSync(() => {
      setMode(initialMode(saved.bind))
      setChecked(names(saved.bind))
      setPortText(saved.port === null ? '' : String(saved.port))
      setClash((c) => (c === null ? c : { ...c, address: false }))
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
    document.getElementById(`${id}-port-control`)?.focus()
  }

  /** "Use this value" on a limit's clash line (GQ.9): the limit takes the fresh
   * figure (the base already holds it) and its flag goes; the focus stays
   * where it is. */
  const takeFigureClash = (name: FigureName) => {
    flushSync(() => {
      setFigStates((prev) => ({
        ...prev,
        [name]: figState(name, figures[name]),
      }))
      setTyped((prev) => ({ ...prev, [name]: false }))
      setClash((c) =>
        c === null ? c : { ...c, figures: { ...c.figures, [name]: false } },
      )
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
  }

  /** "Use this value" on the switch's clash line (77 KA.9): the switch takes
   * the fresh state as KA.4 loads it (the base already holds it) and its flag
   * goes; the focus stays where it is. */
  const takeKaClash = () => {
    flushSync(() => {
      setKa(loadKa(figures.keepalive))
      setClash((c) => (c === null ? c : { ...c, ka: false }))
      setAlert((a) => (a !== null && !a.signIn ? null : a))
    })
  }

  const readAgain = () => {
    // The button is aria-disabled while its read runs; a second click lands
    // nowhere (as the Save's busy guard, BC.11's focus waits for one answer).
    if (rereading) return
    refocus.current = true
    setRereading(true)
    rereadInterfaces()
  }

  // The public addresses the open group names, at every render: the group
  // closes on an edit, so only the selection moves under it.
  const pubs =
    askOpen && interfaces.read === 'ok'
      ? publicAddresses(mode, checked, interfaces.list)
      : []

  /** The clash line of one limit (GQ.9): the fresh figure it changed to
   * elsewhere, in the field's own words and the button that takes it, while
   * the limit is dirty. The value is one text node, the way ElsewhereLine
   * writes it (the tests read the line's text whole). */
  const figureClash = (name: FigureName) => {
    if (clash === null || clash.figures[name] !== true || !figDirty(name))
      return null
    const value = figures[name].value
    return (
      <>
        <p
          className="field-elsewhere"
          id={`${id}-${FIGURE_IDS[name]}-elsewhere`}
        >
          {value === null
            ? t('field-changed-elsewhere-unset')
            : t('field-changed-elsewhere', clashWords(name, value))}
        </p>
        <button
          type="button"
          className="secondary field-elsewhere-use"
          aria-label={t('field-use-elsewhere-for', FIGURE_LABEL[name]())}
          onClick={() => takeFigureClash(name)}
        >
          {t('field-use-elsewhere')}
        </button>
      </>
    )
  }

  /** The switch's clash line (77 KA.9): the fresh state it changed to
   * elsewhere, "on" or "off" (option-on, option-off), or the unset line when
   * the fresh row has no line, and the button that takes it, while the
   * switch is dirty. The value is one text node, as figureClash writes it. */
  const kaClash = () => {
    if (clash === null || clash.ka !== true || !kaDirty()) return null
    const value = figures.keepalive.value
    return (
      <>
        <p className="field-elsewhere" id={`${id}-keepalive-elsewhere`}>
          {value === null
            ? t('field-changed-elsewhere-unset')
            : t(
                'field-changed-elsewhere',
                value ? t('option-on') : t('option-off'),
              )}
        </p>
        <button
          type="button"
          className="secondary field-elsewhere-use"
          aria-label={t(
            'field-use-elsewhere-for',
            t('settings-gateway-keepalive'),
          )}
          onClick={takeKaClash}
        >
          {t('field-use-elsewhere')}
        </button>
      </>
    )
  }

  /** One switching figure's field with its exact line, and after the wait's
   * the short-wait Notice (133.13, .18, .25). */
  const switchField = (name: SwitchName) => {
    const s = SWITCH[name]
    const fieldId = `${id}-${s.id}`
    const exact = exactSeconds(name)
    const notes = [
      ...(exact === null ? [] : [`${fieldId}-exact`]),
      ...(longer.length > 0 && SHORT_WAIT.includes(name)
        ? [`${id}-switch-short`]
        : []),
    ].join(' ')
    return (
      <Fragment key={name}>
        <DefaultBoxField
          id={fieldId}
          label={s.label()}
          hint={s.hint()}
          box={boxLabel(name)}
          ticked={figStates[name].ticked}
          text={figStates[name].text}
          numeric
          unit={switchUnit(s)}
          error={errors[name]?.text}
          after={figureClash(name)}
          sectionNoteId={notes === '' ? undefined : notes}
          onTick={(ticked) => onFigTick(name, ticked)}
          onText={(text) => onFigText(name, text)}
        />
        {exact !== null && (
          <p className="intro" id={`${fieldId}-exact`}>
            {t('settings-gateway-affinity-ttl-exact', String(exact))}
          </p>
        )}
        {name === 'switchWait' && longer.length > 0 && (
          <p className="notice" id={`${id}-switch-short`}>
            <Icon name="triangle-alert" />
            <span>
              {t(
                'settings-gateway-switch-short-wait',
                longer.map((one) => SWITCH[one].label()).join(', '),
              )}
            </span>
          </p>
        )}
      </Fragment>
    )
  }

  return (
    <>
      <h2>{t('settings-gateway-settings-title')}</h2>
      <p className="intro">{t('settings-gateway-settings-intro')}</p>
      <BindChoice
        id={id}
        rows={rows}
        read={interfaces.read}
        rereading={rereading}
        mode={mode}
        checked={checked}
        error={errors.bind?.text ?? null}
        invalid={errors.bind?.invalid ?? null}
        topNotice={
          saved.legacy !== null && (
            // The earlier literal the file still holds (66b BW.7): the
            // Notice names it with the file until a save converts the row,
            // above the radios inside the field (brief 66, 2.4). Its id is
            // the fieldset's description while it shows (66e, 66b-r3.2).
            <p className="notice" id={`${id}-legacy`}>
              <Icon name="triangle-alert" />
              <span>{t('settings-bind-legacy', FILE, saved.legacy)}</span>
            </p>
          )
        }
        topNoticeId={saved.legacy !== null ? `${id}-legacy` : undefined}
        notice={<Notice reason={saved.reason} />}
        onMode={onMode}
        onToggle={onToggle}
        onReadAgain={readAgain}
      />
      <GroupField
        id={`${id}-port`}
        label={t('settings-port')}
        error={errors.port?.text}
        errorAlert
        after={
          clash !== null && clash.address && addressDirty ? (
            <>
              <p className="field-elsewhere" id={`${id}-elsewhere`}>
                {saved.bind === null || saved.port === null
                  ? t('field-changed-elsewhere-unset')
                  : t(
                      'field-changed-elsewhere',
                      t(
                        'bind-clash-value',
                        String(saved.port),
                        bindWords(saved.bind),
                      ),
                    )}
              </p>
              <button
                type="button"
                className="secondary field-elsewhere-use"
                onClick={takeClash}
              >
                {t('field-use-elsewhere')}
              </button>
            </>
          ) : null
        }
      >
        <input
          id={`${id}-port-control`}
          type="text"
          className="number"
          inputMode="numeric"
          value={portText}
          aria-labelledby={`${id}-port-label`}
          aria-invalid={errors.port === undefined ? undefined : 'true'}
          aria-describedby={
            [
              ...(errors.port === undefined ? [] : [`${id}-port-error`]),
              ...(clash !== null && clash.address && addressDirty
                ? [`${id}-elsewhere`]
                : []),
            ].join(' ') || undefined
          }
          onChange={(e) => onPort(e.target.value)}
        />
      </GroupField>
      {/* The five limits (GQ.2, 75 AT.1): between the Port and the Save, in
          the order the checks run in (GQ.6). */}
      <DefaultBoxField
        id={`${id}-in-flight`}
        label={t('settings-gateway-in-flight')}
        hint={t('settings-gateway-in-flight-hint')}
        box={boxLabel('inFlight')}
        ticked={figStates.inFlight.ticked}
        text={figStates.inFlight.text}
        numeric
        unit={t('settings-gateway-unit-requests')}
        error={errors.inFlight?.text}
        after={figureClash('inFlight')}
        sectionNoteId={`${id}-memory`}
        onTick={(ticked) => onFigTick('inFlight', ticked)}
        onText={(text) => onFigText('inFlight', text)}
      />
      <DefaultBoxField
        id={`${id}-queue-length`}
        label={t('settings-gateway-queue-length')}
        hint={t('settings-gateway-queue-length-hint')}
        box={boxLabel('queueLength')}
        ticked={figStates.queueLength.ticked}
        text={figStates.queueLength.text}
        numeric
        unit={t('settings-gateway-unit-requests')}
        error={errors.queueLength?.text}
        after={figureClash('queueLength')}
        sectionNoteId={queueOff ? `${id}-queue-off` : undefined}
        onTick={(ticked) => onFigTick('queueLength', ticked)}
        onText={(text) => onFigText('queueLength', text)}
      />
      {queueOff && (
        <p className="intro" id={`${id}-queue-off`}>
          {t('settings-gateway-queue-off')}
        </p>
      )}
      <DefaultBoxField
        id={`${id}-queue-wait`}
        label={t('settings-gateway-queue-wait')}
        hint={t('settings-gateway-queue-wait-hint')}
        box={boxLabel('queueWait')}
        ticked={figStates.queueWait.ticked}
        text={figStates.queueWait.text}
        numeric
        unit={'s'}
        error={errors.queueWait?.text}
        after={figureClash('queueWait')}
        onTick={(ticked) => onFigTick('queueWait', ticked)}
        onText={(text) => onFigText('queueWait', text)}
      />
      <DefaultBoxField
        id={`${id}-body-size`}
        label={t('settings-gateway-body-size')}
        hint={t('settings-gateway-body-size-hint')}
        box={boxLabel('bodySize')}
        ticked={figStates.bodySize.ticked}
        text={figStates.bodySize.text}
        numeric
        unit={'MiB'}
        error={errors.bodySize?.text}
        after={figureClash('bodySize')}
        sectionNoteId={`${id}-memory`}
        onTick={(ticked) => onFigTick('bodySize', ticked)}
        onText={(text) => onFigText('bodySize', text)}
      />
      {/* The memory line (GQ.3): after the body size field, in both inputs'
          descriptions, no live region (it follows typing). Past the node's
          RAM (68 GQ.13) the same element draws as a Notice, still in both
          descriptions and still no live region. */}
      <p className={overRam === null ? 'intro' : 'notice'} id={`${id}-memory`}>
        {overRam !== null ? (
          <>
            <Icon name="triangle-alert" />
            <span>
              {t(
                'settings-gateway-memory-over-ram',
                memoryWords(overRam.inFlight * overRam.bodySize),
                String(overRam.inFlight),
                String(overRam.bodySize),
                memoryWords(overRam.ram),
              )}
            </span>
          </>
        ) : memoryComplete &&
          inFlightFigure !== null &&
          bodySizeFigure !== null ? (
          t(
            'settings-gateway-memory',
            memoryWords(inFlightFigure * bodySizeFigure),
            String(inFlightFigure),
            String(bodySizeFigure),
          )
        ) : (
          t('settings-gateway-memory-incomplete')
        )}
      </p>
      {/* The stickiness field (75 AT.1): last of the five, after the memory
          line the four above it feed and before the restart note. Its input
          reads minutes (75 section 1); the exact line under it names the
          file's seconds while the field is clean over a line that is not a
          whole number of minutes (75 AT.4). */}
      <DefaultBoxField
        id={`${id}-affinity-ttl`}
        label={t('settings-gateway-affinity-ttl')}
        hint={t('settings-gateway-affinity-ttl-hint')}
        box={boxLabel('affinityTtl')}
        ticked={figStates.affinityTtl.ticked}
        text={figStates.affinityTtl.text}
        numeric
        unit={'min'}
        error={errors.affinityTtl?.text}
        after={figureClash('affinityTtl')}
        sectionNoteId={
          ttlExact !== null ? `${id}-affinity-ttl-exact` : undefined
        }
        onTick={(ticked) => onFigTick('affinityTtl', ticked)}
        onText={(text) => onFigText('affinityTtl', text)}
      />
      {ttlExact !== null && (
        <p className="intro" id={`${id}-affinity-ttl-exact`}>
          {t('settings-gateway-affinity-ttl-exact', String(ttlExact))}
        </p>
      )}
      {/* The keepalive fields (77 KA.3): after the stickiness field and its
          exact line, before the restart note, in the order Keepalive, idle,
          interval, count. The switch is a Default box and an "On" checkbox
          (decision 1a: a Switch writes at once, this one is part of the one
          Save); the three figures render disabled while keepalive is off
          (KA.5), their state and text kept and their About toggles operable. */}
      <GroupField
        id={`${id}-keepalive`}
        label={t('settings-gateway-keepalive')}
        hint={t('settings-gateway-keepalive-hint')}
        error={errors.keepalive?.text}
        after={kaClash()}
      >
        <Check
          id={`${id}-keepalive-box`}
          text={t('field-default')}
          checked={ka.ticked}
          onChange={onKaBox}
          aria={
            errors.keepalive !== undefined && ka.ticked
              ? {
                  'aria-describedby': `${id}-keepalive-error`,
                  'aria-invalid': true,
                }
              : undefined
          }
        />
        <Check
          id={`${id}-keepalive-control`}
          text={t('settings-gateway-keepalive-on')}
          checked={ka.ticked ? figures.keepalive.effective : ka.on}
          disabled={ka.ticked}
          onChange={onKaOn}
          aria={
            kaOnDesc === ''
              ? undefined
              : {
                  'aria-describedby': kaOnDesc,
                  ...(kaOwnError ? { 'aria-invalid': true } : {}),
                }
          }
        />
      </GroupField>
      <DefaultBoxField
        id={`${id}-keepalive-idle`}
        label={t('settings-gateway-keepalive-idle')}
        hint={t('settings-gateway-keepalive-idle-hint')}
        box={boxLabel('keepaliveIdle')}
        ticked={figStates.keepaliveIdle.ticked}
        text={figStates.keepaliveIdle.text}
        numeric
        unit={'s'}
        error={errors.keepaliveIdle?.text}
        after={figureClash('keepaliveIdle')}
        disabled={!keepaliveOn}
        sectionNoteId={`${id}-keepalive-time`}
        onTick={(ticked) => onFigTick('keepaliveIdle', ticked)}
        onText={(text) => onFigText('keepaliveIdle', text)}
      />
      <DefaultBoxField
        id={`${id}-keepalive-interval`}
        label={t('settings-gateway-keepalive-interval')}
        hint={t('settings-gateway-keepalive-interval-hint')}
        box={boxLabel('keepaliveInterval')}
        ticked={figStates.keepaliveInterval.ticked}
        text={figStates.keepaliveInterval.text}
        numeric
        unit={'s'}
        error={errors.keepaliveInterval?.text}
        after={figureClash('keepaliveInterval')}
        disabled={!keepaliveOn}
        sectionNoteId={`${id}-keepalive-time`}
        onTick={(ticked) => onFigTick('keepaliveInterval', ticked)}
        onText={(text) => onFigText('keepaliveInterval', text)}
      />
      <DefaultBoxField
        id={`${id}-keepalive-count`}
        label={t('settings-gateway-keepalive-count')}
        hint={t('settings-gateway-keepalive-count-hint')}
        box={boxLabel('keepaliveCount')}
        ticked={figStates.keepaliveCount.ticked}
        text={figStates.keepaliveCount.text}
        numeric
        unit={t('settings-gateway-unit-probes')}
        error={errors.keepaliveCount?.text}
        after={figureClash('keepaliveCount')}
        disabled={!keepaliveOn}
        sectionNoteId={`${id}-keepalive-time`}
        onTick={(ticked) => onFigTick('keepaliveCount', ticked)}
        onText={(text) => onFigText('keepaliveCount', text)}
      />
      {/* The derived keepalive line (77 KA.10): after the count field, before
          the restart note, in the three inputs' descriptions, no live region
          (it follows typing, as the memory line does). */}
      <p className="intro" id={`${id}-keepalive-time`}>
        {kaTimeText}
      </p>
      {/* Switching between instances (133.13): four figures in sight, five
          folded. */}
      <h3 className="subgroup">{t('settings-gateway-switch-title')}</h3>
      <p className="intro">{t('settings-gateway-switch-intro')}</p>
      {SWITCH_NAMES.filter((name) => !SWITCH[name].folded).map(switchField)}
      <details id={`${id}-switch-more`} open={foldAtArrival}>
        <summary>{t('settings-gateway-switch-more')}</summary>
        {SWITCH_NAMES.filter((name) => SWITCH[name].folded).map(switchField)}
      </details>
      {/* The section's end, in the control column from 45em (123 SL123.11). */}
      <div className="section-end">
        {/* The GQ.4 restart note, right before the Save, in its description. */}
        {running && (
          <p className="intro" id={`${id}-restart-note`}>
            {switchOnly
              ? t('settings-gateway-switch-save-note')
              : t('settings-gateway-restart-note')}
          </p>
        )}
        <button
          id={`${id}-save`}
          type="button"
          className="secondary section-save"
          aria-disabled={busy || !dirty ? 'true' : undefined}
          aria-describedby={running ? `${id}-restart-note` : undefined}
          onClick={save}
        >
          {running && !switchOnly
            ? t('settings-gateway-settings-save-restart')
            : t('settings-gateway-settings-save')}
        </button>
        {askOpen && pubs.length > 0 && (
          <PublicConfirm
            id={id}
            pubs={pubs}
            busy={busy}
            verb={t('settings-gateway-confirm-save')}
            onSave={() => void submit()}
            onCancel={closeAsk}
          />
        )}
        {/* The status speaks only while it has words (58 GS.11: the page's four
          live regions at load), the alert when it has one. */}
        {status !== '' && <p role="status">{status}</p>}
        {alert !== null && (
          <p role="alert" className={alert.error ? 'save-alert' : undefined}>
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
      </div>
      {ask.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => ask.close()} />
      )}
    </>
  )
}

/** The public confirm group (BC.8, decision 5): the question, the Notice naming
 * the public addresses, then Save and Cancel in the row of the app's
 * `.confirm-group` component, Cancel focused on mount (the verb one Tab away),
 * Escape closing it. `verb` is the sending verb's text; it defaults to the bind
 * confirm's `bind-confirm-save` (brief 66 BC.8, and BI.8: the instance page's
 * stopped confirm carries it), and the Gateway section names its own,
 * `settings-gateway-confirm-save` (66a review: the verb says what the save
 * does to the addresses the choice holds). */
function PublicConfirm({
  id,
  pubs,
  busy,
  verb = t('bind-confirm-save'),
  onSave,
  onCancel,
}: {
  id: string
  pubs: string[]
  busy: boolean
  /** The verb's text, the section's t() of its key. */
  verb?: string
  onSave: () => void
  onCancel: () => void
}) {
  useEffect(() => {
    document.getElementById(`${id}-confirm-cancel`)?.focus()
  }, [id])
  return (
    <div
      id={`${id}-confirm`}
      className="confirm-group"
      role="group"
      aria-labelledby={`${id}-confirm-question`}
      aria-describedby={`${id}-confirm-public`}
      onKeyDown={(e) => {
        if (e.key === 'Escape') onCancel()
      }}
    >
      <p id={`${id}-confirm-question`}>{t('bind-public-question')}</p>
      <p id={`${id}-confirm-public`} className="notice">
        <Icon name="triangle-alert" />
        <span>{t('bind-public-gateway', pubs.join(', '))}</span>
      </p>
      <div className="save-actions">
        <button
          type="button"
          className="primary"
          aria-disabled={busy || undefined}
          onClick={onSave}
        >
          {verb}
        </button>
        <button
          id={`${id}-confirm-cancel`}
          type="button"
          className="secondary"
          aria-disabled={busy || undefined}
          onClick={onCancel}
        >
          {t('confirm-cancel')}
        </button>
      </div>
    </div>
  )
}
