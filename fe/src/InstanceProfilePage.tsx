// One instance profile's page (#/profiles/instance/<id>, signed in). Brief 26:
// 26.5 is its head, the link back to the list, the id as the h1 and the row of
// the instances that run it; 26.6 is the Server profile section, the profile it
// runs as a link to that profile and the switch to every other profile of the
// pool; 26.7 and 26.8 are the Model profiles section, the entries in the file's
// order with their placement count, the add of a model profile the node has and
// the remove of one; and 26.12 is the restart offer a write leaves when its
// answer names the instances running the profile. The wire is
// fe/briefs/api-contract.md IP4, whose three writes carry no revision. Every
// text is in strings/en_US.json.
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
  type Reply,
  sessionEnded,
  sessionRevoked,
} from './api.ts'
import { FieldError, Hint } from './Field.tsx'
import { HintBox, HintTip, useHint } from './Hint.tsx'
import { Icon } from './Icon.tsx'
import {
  NamesFailed,
  statusWithNames,
  useReadAgainFocus,
} from './NamesFailed.tsx'
import {
  useNames,
  writeName,
  type NamesView,
  type Pool as NamePool,
} from './names.ts'
import { profileNameFailure, useNameEdit } from './NameEdit.tsx'
import {
  InstanceLink,
  readPool,
  type NameOf,
  type PoolRow,
} from './Instances.tsx'
import PageHeading from './PageHeading.tsx'
import { LLAMA, STRATA, engineEntries, useEngines } from './engines.ts'
import DownloadPanel from './DownloadPanel.tsx'
import StrataPrepare, {
  offerPrepared,
  signalPrepared,
  type Started,
} from './StrataPrepare.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import {
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import { setEntryEnabled } from './entryEnabled.ts'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { NotConvergedRows } from './NotConverged.tsx'
import { ConfirmRow, RowDelete } from './RowDelete.tsx'
import { AnotherRow } from './ShadowAnother.tsx'
import { SignInDialog } from './SignIn.tsx'
import { LoadingText } from './Skeleton.tsx'
import { CopyField, StartFromRadios, type Source } from './StartFrom.tsx'
import { suggestShadowName } from './shadowNames.ts'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'
import { reasonWords, rowsOf, type NotConvergedRow } from './unfit.ts'
import { revealForm } from './revealForm.ts'

/** One model entry of the profile: its id, how many placement keys it has
 *  (26.7's Placement column), and their values when the reply gives them (86.1). */
type Entry = {
  id: string
  /** The name a client selects the Shadow by; absent on a reply that gives none. */
  name?: string
  /** The original the entry is a Shadow of (88.6). */
  shadowOf?: { id: string; name: string }
  keys: number
  values?: Record<string, string>
  /** The configuration's switch (brief 96): absent in a reply means enabled. */
  enabled: boolean
}

/** What one profile's read gave: the head's facts and the two sections' file,
 *  a message, or the session. */
type Answer =
  | {
      /** The profile's name, null when the file could not be named (28 V2b.2). */
      name: string | null
      server: string
      models: Entry[]
      usedBy: string[]
    }
  /** 404 `no-instance-profile-named`: the page says so (26.5). */
  | 'missing'
  | 'failed'
  | 'signed-out'
  | 'revoked'

/** The pool of one section's select: the rows, or the words of a read that
 *  failed, with the Sign in when it says the session is gone. */
type Pool =
  | {
      ids: string[]
      /** Each model profile's engines (98.8: the picker lists its engine's;
       *  NB7, brief 121 MP121.5: one per form). */
      engines: Record<string, string[]>
    }
  | { failed: string; signIn: boolean }

/** A write's refusal: its words, where they go (the field it names, with the
 *  field's name, or the section's alert), whether a Sign in belongs to them,
 *  and whether the file is read again. */
type Refusal = {
  text: string
  signIn: boolean
  /** The field the reply names, and the field of the section that shows it. */
  field: string | null
  /** Section 3's 409 `stale-revision`: the words say the page has read the
   *  file again, so it does. */
  reread: boolean
}

/** The answer of one of the page's three writes: the ids the answer says run
 *  the profile (26.12's offer), or the refusal with its words. */
type Written =
  | { ok: true; running: string[]; unfit: NotConvergedRow[] }
  | ({ ok: false } & Refusal)

/** A request that did not go through. */
export const FAILED: Refusal = {
  text: t('request-failed'),
  signIn: false,
  field: null,
  reread: false,
}

/** The session's two answers, shared by every write (api-contract.md 3). */
function sessionRefusal(reply: Reply): Refusal | null {
  if (sessionEnded(reply))
    return {
      text: t('session-ended-retry'),
      signIn: true,
      field: null,
      reread: false,
    }
  if (sessionRevoked(reply))
    return {
      text: t('session-revoked'),
      signIn: false,
      field: null,
      reread: false,
    }
  return null
}

/** The refusals of one write: for each api key it can answer with, the words
 *  (the key named in the code, as the strings rule asks) and the field of the
 *  section it names, '' when it names none. `reread` is a refusal that says the
 *  record the page shows is not the manager's: the page reads it again, so the
 *  stale row or the stale option goes (section 3). */
type RefusalKeys = Record<
  string,
  {
    words: (args: string[]) => string
    field: string
    reread?: boolean
    /** The key names its field on its own: the field is marked even when the
     *  reply carries no `field` (the Shadow add's keys, 88.4). */
    byKey?: boolean
  }
>

/** The answer of a write that was refused: the words of the keys of 26.6 and
 *  26.8, each with the field of the page it marks, and the generic words for
 *  the rest. `profile` is the id in the address: a reply that says the record
 *  of the address is gone carries no args, so the page names it. */
function refusalOf(profile: string, reply: Reply, keys: RefusalKeys): Refusal {
  const refusal = apiError(reply.body)
  const key = refusal?.key ?? ''
  const named = keys[key]
  // 81 (brief 81 1.4): a refusal naming the add's `from` field belongs to the
  // copy source picker, so the target profile's gone record never names it.
  const fromField = isRecord(reply.body) && reply.body.field === 'from'
  const text =
    key === 'no-instance-profile-named' && !fromField
      ? t('api-no-instance-profile-named', profile)
      : named !== undefined
        ? named.words(refusalArgs(refusal))
        : reply.status === 503
          ? t('api-client-unavailable')
          : key !== ''
            ? t('api-other', key)
            : t('request-failed')
  return {
    text,
    signIn: false,
    reread: named?.reread === true,
    field: fromField
      ? 'from'
      : named !== undefined &&
          named.field !== '' &&
          isRecord(reply.body) &&
          (reply.body.field === named.field ||
            (reply.body.field === undefined && named.byKey === true))
        ? named.field
        : null,
  }
}

const refusalArgs = (refusal: { args: string[] } | null): string[] =>
  refusal?.args ?? []

/** The ids the answer says run the profile (26.12). */
function runningIds(body: unknown): string[] {
  if (!isRecord(body) || !Array.isArray(body.running)) return []
  return body.running.filter((id): id is string => typeof id === 'string')
}

/** One write of the contract: the path, the method, the body the path takes
 *  (none for the delete), and the keys of its refusals. */
async function write(
  path: string,
  method: 'PUT' | 'POST' | 'DELETE',
  body: Record<string, string> | null,
  profile: string,
  keys: RefusalKeys,
): Promise<Written> {
  try {
    const reply = await call(path, {
      method,
      ...(body === null
        ? {}
        : {
            headers: { 'Content-Type': 'application/json' },
            body: JSON.stringify(body),
          }),
    })
    return writtenOf(reply, profile, keys)
  } catch {
    return { ok: false, ...FAILED }
  }
}

/** The answer of one of the three writes, read as every write of the page reads
 *  it: the session's answers, the refusal of `keys`, or the ids it says run. The
 *  writes carry no revision (section 3, the coordinator's ruling after
 *  api-contract.md IP4), so no answer here is a `stale-revision`: the refusals
 *  that say the page is behind are the keyed ones of `keys`. */
export function writtenOf(
  reply: Reply,
  profile: string,
  keys: RefusalKeys,
): Written {
  const gone = sessionRefusal(reply)
  if (gone !== null) return { ok: false, ...gone }
  if (!reply.ok) return { ok: false, ...refusalOf(profile, reply, keys) }
  return {
    ok: true,
    running: runningIds(reply.body),
    unfit: rowsOf(reply.body),
  }
}

/** A POST of one write of the contract: the session's answers and the write's
 *  refusal mapping (`refusalOf`), and `unknown` for the answers that leave the
 *  outcome open (a 503 or 504, or a create answered with no id). */
type Posted =
  | { ok: true; body: unknown; running: string[]; unfit: NotConvergedRow[] }
  | ({ ok: false; unknown: boolean } & Refusal)

async function post(
  path: string,
  body: Record<string, string>,
  profile: string,
  keys: RefusalKeys,
  options: {
    /** A create answered with no id is an unknown outcome. */
    needId: boolean
    /** The caller shows a 503 as the client unavailable answer, not as an
     *  unknown outcome (the Shadow add, 88.4). */
    refused503?: boolean
  },
): Promise<Posted> {
  let reply: Reply
  try {
    reply = await call(path, {
      method: 'POST',
      headers: { 'Content-Type': 'application/json' },
      body: JSON.stringify(body),
    })
  } catch {
    return { ok: false, unknown: false, ...FAILED }
  }
  const gone = sessionRefusal(reply)
  if (gone !== null) return { ok: false, unknown: false, ...gone }
  if (reply.status === 504 || (reply.status === 503 && !options.refused503))
    return { ok: false, unknown: true, ...FAILED }
  if (!reply.ok)
    return { ok: false, unknown: false, ...refusalOf(profile, reply, keys) }
  const made = isRecord(reply.body) ? reply.body.id : undefined
  if (options.needId && (typeof made !== 'string' || made === ''))
    return { ok: false, unknown: true, ...FAILED }
  return {
    ok: true,
    body: reply.body,
    running: runningIds(reply.body),
    unfit: rowsOf(reply.body),
  }
}

/** The path of one profile, and of its three model routes (IP4). */
const profilePath = (profile: string) =>
  `/api/profiles/instance/${encodeURIComponent(profile)}`
const modelsPath = (profile: string) => `${profilePath(profile)}/models`
const modelPath = (profile: string, model: string) =>
  `${modelsPath(profile)}/${encodeURIComponent(model)}`

/** The original an entry is a Shadow of (88.6); none when the reply gives none.
 *  A null name (the bff's names store is unread) is kept as '' (88.6). */
function shadowOfOf(value: unknown): { id: string; name: string } | undefined {
  if (!isRecord(value) || typeof value.id !== 'string') return undefined
  return {
    id: value.id,
    name: typeof value.name === 'string' ? value.name : '',
  }
}

/** The count of an entry's placement keys: a reply that names none has none. */
function count(value: unknown): number {
  return typeof value === 'number' && value > 0 ? Math.trunc(value) : 0
}

/** The keys the Placement cell shows by name (86.6); the others are counted. */
const PLACED_KEYS = ['ctx-size', 'device', 'tensor-split']
/** The same for a Strata entry (105.2). */
const STRATA_PLACED_KEYS = ['max-context', 'gpu']

/** An entry's values as the reply gives them (86.1); none when the reply has none. */
function valuesOf(value: unknown): Record<string, string> | undefined {
  if (!isRecord(value)) return undefined
  const values: Record<string, string> = {}
  for (const [key, text] of Object.entries(value)) {
    if (typeof text === 'string') values[key] = text
  }
  return values
}

/** The Placement cell (brief 86.6 to 86.9): the context, the GPUs, then the count of the other keys,
 *  from the entry's values; the count in words when neither the context nor a GPU is set. */
function placementCell(entry: Entry, strata: boolean): ReactNode {
  if (entry.keys === 0) {
    return (
      <span className="muted">
        {strata
          ? t('instance-profile-placement-default-strata')
          : t('instance-profile-placement-default')}
      </span>
    )
  }
  const values = entry.values
  const ctx = values?.[strata ? 'max-context' : 'ctx-size']?.trim() ?? ''
  const devices = (values?.[strata ? 'gpu' : 'device'] ?? '')
    .split(',')
    .map((id) => id.trim())
    .filter((id) => id !== '')
  if (!values || (ctx === '' && devices.length === 0)) {
    return entry.keys === 1
      ? t('instance-profile-placement-count-one')
      : t('instance-profile-placement-count', String(entry.keys))
  }
  const others = Object.keys(values).filter(
    (key) => !(strata ? STRATA_PLACED_KEYS : PLACED_KEYS).includes(key),
  ).length
  const parts = [
    ...(ctx === '' ? [] : [t('instance-profile-placement-ctx', ctx)]),
    ...(devices.length === 0
      ? []
      : [
          strata
            ? t('instance-profile-placement-gpu', devices.join(', '))
            : devices.join(', '),
        ]),
    ...(others === 0
      ? []
      : [
          others === 1
            ? t('instance-profile-placement-more-one')
            : t('instance-profile-placement-more', String(others)),
        ]),
  ]
  // Each part but the last holds its own separator, so no line break falls
  // between a part and its dot (87.7).
  return parts.map((part, i) => (
    <span key={i} className="placement-part">
      {part}
      {i < parts.length - 1 && (
        <>
          <span className="visually-hidden">, </span>
          <span aria-hidden="true">{'\u00a0\u00b7\u00a0'}</span>
        </>
      )}
    </span>
  ))
}

async function readProfile(id: string): Promise<Answer> {
  try {
    const reply = await call(profilePath(id))
    if (sessionEnded(reply)) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      return apiError(reply.body)?.key === 'no-instance-profile-named'
        ? 'missing'
        : 'failed'
    }
    const body = reply.body
    // The record names its server and lists its models: any other body is no profile.
    if (
      !isRecord(body) ||
      typeof body.server !== 'string' ||
      !Array.isArray(body.models)
    )
      return 'failed'
    const usedBy = Array.isArray(body.usedBy)
      ? body.usedBy.filter((id): id is string => typeof id === 'string')
      : []
    const models = Array.isArray(body.models)
      ? body.models.flatMap((entry) =>
          isRecord(entry) && typeof entry.id === 'string'
            ? [
                {
                  id: entry.id,
                  name: typeof entry.name === 'string' ? entry.name : undefined,
                  shadowOf: shadowOfOf(entry.shadowOf),
                  keys: count(entry.keys),
                  values: valuesOf(entry.values),
                  enabled: entry.enabled !== false,
                },
              ]
            : [],
        )
      : []
    return {
      name: typeof body.name === 'string' ? body.name : null,
      server: typeof body.server === 'string' ? body.server : '',
      models,
      usedBy,
    }
  } catch {
    return 'failed'
  }
}

/** The model profiles of the node, for the add's select. */
async function readModelPool(): Promise<Pool> {
  try {
    const reply = await call('/api/profiles/model')
    if (sessionEnded(reply))
      return { failed: t('session-ended-retry'), signIn: true }
    if (sessionRevoked(reply))
      return { failed: t('session-revoked'), signIn: false }
    if (!reply.ok || !Array.isArray(reply.body))
      return { failed: t('instance-profile-models-load-failed'), signIn: false }
    return {
      ids: reply.body.flatMap((row) =>
        isRecord(row) && typeof row.id === 'string' ? [row.id] : [],
      ),
      engines: Object.fromEntries(
        reply.body.flatMap((row) =>
          isRecord(row) && typeof row.id === 'string'
            ? [[row.id, (engineEntries(row) ?? []).map((e) => e.id)]]
            : [],
        ),
      ),
    }
  } catch {
    return { failed: t('instance-profile-models-load-failed'), signIn: false }
  }
}

/** The DOM id prefix of one entry's row: after an add or a remove the focus
 *  moves to a row's link, and a row's − keeps its own (26.8). */
const rowId = (model: string) => `model-${encodeURIComponent(model)}`

/** The switch of a Strata configuration the one-model rule holds (98d.4): a
 *  focusable control that shows its reason on hover, on focus and on a tap, as a
 *  row's minus does (Hint.tsx). The reason is the switch's description. */
function OneModelHint({
  held,
  reason,
  children,
}: {
  held: boolean
  reason: string
  children: ReactNode
}) {
  const box = useRef<HTMLSpanElement>(null)
  const tip = useRef<HTMLSpanElement>(null)
  const hint = useHint(held, box)
  return (
    <HintBox boxRef={box} tipRef={tip} hint={hint} tap>
      {children}
      {held && hint.shown && (
        <HintTip tipRef={tip} anchorRef={box} reason={reason} />
      )}
    </HintBox>
  )
}

/** The DOM id of the add: the focus lands on it when the last row goes (26.8). */
const ADD_ID = 'instance-profile-models-add'

/** A reference's name for a text (28 V2a.3, V2a.4): nothing while the first
 *  names read is awaited, else the name, or name-unread when the read gave none. */
function refName(names: NamesView, pool: NamePool, id: string): string {
  if (names.names === null) return ''
  return names.nameOf(pool, id) ?? t('name-unread')
}

/** The Download panel's callbacks the page has nothing to do for. */
const quietly = () => {}

export default function InstanceProfilePage({
  id,
  nameOf,
  onSignedOut,
  onRenewed,
}: {
  /** The id in the route: the h1, and the path of the read. */
  id: string
  /** The name of an instance by its id: the Used by row says the word the
   *  menu uses (16 17f.4). */
  nameOf: NameOf
  /** A read answered 401, or a session read revoked. */
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in one section's dialog answers: true when the page kept it. */
  onRenewed: (session: Session) => boolean
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The names of the server, instance and model profiles the page names (28 V2b).
  const names = useNames()
  // The model profiles the add lists: null while the read is awaited.
  const [pool, setPool] = useState<Pool | null>(null)
  // Bumped when a section asks for the pool again (the add's refusals).
  const [poolReads, setPoolReads] = useState(0)
  // The sign-ins the page kept: each section clears the alert the ended session
  // left, and reads what it lists again.
  const [renewals, setRenewed] = useState(0)

  useEffect(() => {
    let live = true
    readProfile(id).then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
    return () => {
      live = false
    }
  }, [id, onSignedOut])

  const engines = useEngines()
  // The Download panel's signal for a Strata prepare the Add form starts (99.10).
  const [prepSignal, setPrepSignal] = useState({ count: 0, confirmed: 0 })
  // The server profiles the server section read: the profile's engine is its
  // server profile's (98.7, 98.8), unknown until that read answers.
  const [serverRows, setServerRows] = useState<PoolRow[] | null>(null)
  const engine =
    answer !== undefined && typeof answer === 'object'
      ? answer.server === ''
        ? LLAMA
        : serverRows?.find((row) => row.id === answer.server)?.engine
      : undefined

  // The pool of the add's select, at the opening and after each sign-in: the
  // model profiles are the manager's, never the page's.
  useEffect(() => {
    let live = true
    readModelPool().then((p) => {
      if (live) setPool(p)
    })
    return () => {
      live = false
    }
  }, [renewals, poolReads])

  /** The file read again after a write, so the sections show what the manager
   *  holds (section 3). The render is flushed: a section moves the focus to a
   *  row the read brought, and that row must be on screen when it does. This
   *  moves no focus itself: a write's focus is its own. The answer is false when
   *  the read brought no record back (a 503, a network fault): the write may
   *  have worked, so the page keeps the record it shows, and the section that
   *  asked says its read failed (section 3, the review). */
  const reread = useCallback(async (): Promise<boolean> => {
    const a = await readProfile(id)
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return false
    }
    if (a === 'failed') return false
    flushSync(() => setAnswer(a))
    return true
  }, [id, onSignedOut])

  // The Download panel's Strata discard says so on the page's status line (99.16),
  // and a done Strata prepare re-reads the Configurations table and the names (99.18).
  // Kept with the start count it was said at: a later start of a prepare empties
  // it, the paragraph staying mounted (106.10, as 105.10 on the model page).
  const [panelStatus, setPanelStatus] = useState({ text: '', count: 0 })
  const namesRead = names.read
  const rereadRows = useCallback(() => {
    void reread()
    void namesRead()
  }, [reread, namesRead])

  /** The file read again after an accepted rename (28 V2d N1, N3): a record or
   *  the gone state replaces the answer (the gone state takes the focus on the
   *  h1); any other failure keeps the record and shows the name the write sent. */
  async function readAfterRename(sent?: string): Promise<void> {
    const a = await readProfile(id)
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return
    }
    if (a !== 'failed') {
      flushSync(() => setAnswer(a))
      if (a === 'missing') focusHeading()
      return
    }
    if (sent !== undefined)
      flushSync(() =>
        setAnswer((now) =>
          typeof now === 'object' ? { ...now, name: sent } : now,
        ),
      )
  }

  const docName = typeof answer === 'object' ? answer.name : undefined
  const shown =
    typeof docName === 'string' ? docName : t('instance-profile-heading')
  const nameUnread = typeof answer === 'object' && docName === null
  // A reference the names read does not give (28 V2b.1, V2a.4): the page says so
  // with its own name read fine.
  // A Shadow's Model column shows its original (88.19): unread when the original
  // has no name, whatever the Shadow's own name; the names read holds model
  // profiles only, so the Shadow's own id is no key for it.
  const modelUnread = (m: Entry) =>
    m.shadowOf === undefined
      ? names.nameOf('model', m.id) === null
      : !m.name ||
        (!m.shadowOf.name && names.nameOf('model', m.shadowOf.id) === null)
  const refUnread =
    typeof answer === 'object' &&
    names.names !== null &&
    ((answer.server !== '' && names.nameOf('server', answer.server) === null) ||
      answer.models.some(modelUnread))
  const namesUnread = nameUnread || refUnread
  // Read again (28 V2b.1, V2b.2): the page's read and the names read together.
  // The focus goes to the h1 once the name is read; while it is not, it stays
  // on the button. A failed read says so in the status.
  const [readFailed, setReadFailed] = useState(false)
  const again = useReadAgainFocus(nameUnread, namesUnread)
  // The sign-in of a rename's 401 (28 V2d.5): the page's own dialog.
  const [renameAsking, setRenameAsking] = useState(false)
  // The pencil after the heading (28 V2d.1): the name the page shows, and none
  // while the name is not read or the page is not found.
  const edit = useNameEdit({
    fieldId: 'instance-profile-name',
    current: typeof docName === 'string' ? docName : undefined,
    words: {
      edit: t('profile-name-edit'),
      label: t('profile-name-label'),
      hint: t('profile-name-hint'),
      save: t('profile-name-save'),
      cancel: t('profile-name-cancel'),
      saving: t('profile-name-saving'),
    },
    empty: t('field-error-required'),
    outcomeOf: (trimmed, sent) =>
      sent ? t('profile-name-saved', trimmed) : '',
    write: (trimmed) => writeName('instance', id, trimmed),
    failure: (result) => profileNameFailure('instance', result),
    renewals,
    onSignIn: () => setRenameAsking(true),
    onSaved: (sent) => {
      void readAfterRename(sent)
      void names.read()
    },
  })
  function renameSignedIn(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setRenameAsking(false)
      if (kept) setRenewed((n) => n + 1)
    })
    if (kept) document.getElementById('instance-profile-name')?.focus()
  }
  function closeRenameAsking() {
    flushSync(() => setRenameAsking(false))
    document.getElementById('instance-profile-name')?.focus()
  }

  return (
    <>
      {/* The link back to the list, before the h1 (26.5, as the server
          profile's page does, 16 17a.5). */}
      <p className="model-profile-back">
        <a href="#/profiles/instance">
          <Icon name="chevron-left" />
          {t('instance-profile-back')}
        </a>
      </p>
      {/* The h1 is the profile's name (28 V2b.1): the kind's heading while the
          read has not answered, and the names-failed line when it is unnamed. */}
      <PageHeading text={shown} actions={edit.pencil} />
      {edit.block}
      {engine === STRATA && (
        <DownloadPanel
          only="strata"
          signal={prepSignal}
          onRenewed={onRenewed}
          onReread={quietly}
          onStatus={(text) => setPanelStatus({ text, count: prepSignal.count })}
          rereadRows={rereadRows}
        />
      )}
      {engine !== undefined && engines.showEngine(engine) && (
        <p className="muted">
          {t('instance-profile-engine', engines.engineName(engine))}
        </p>
      )}
      {/* A failed Read again says its failure alone, in the status (28 V2b.2). */}
      <p role="status">
        {readFailed
          ? t('instance-profiles-failed')
          : statusWithNames(
              panelStatus.count === prepSignal.count ? panelStatus.text : '',
              namesUnread,
              names.reading,
            )}
      </p>
      {namesUnread && (
        <button
          type="button"
          className="secondary names-again"
          onClick={() =>
            again(() =>
              Promise.all([reread(), names.read()]).then(([ok]) =>
                setReadFailed(!ok),
              ),
            )
          }
        >
          {t('read-again')}
        </button>
      )}
      {answer === undefined ? (
        <LoadingText text={t('instance-profiles-loading')} />
      ) : typeof answer === 'object' ? (
        <>
          <dl className="assets">
            <dt>{t('instance-profiles-column-used-by')}</dt>
            {answer.usedBy.length === 0 ? (
              <dd className="muted">{t('instance-profiles-unused')}</dd>
            ) : (
              <dd>
                {answer.usedBy.map((used, n) => (
                  <span key={used}>
                    {n > 0 && ', '}
                    <InstanceLink id={used} nameOf={nameOf} />
                  </span>
                ))}
              </dd>
            )}
          </dl>
          <ServerSection
            profile={id}
            server={answer.server}
            onPool={setServerRows}
            namesAbove={namesUnread}
            nameOf={nameOf}
            renewals={renewals}
            onRenewed={onRenewed}
            onKept={() => setRenewed((n) => n + 1)}
            onChanged={reread}
          />
          <ModelSection
            profile={id}
            models={answer.models}
            onPoolReread={() => setPoolReads((n) => n + 1)}
            pool={pool}
            engine={engine}
            nameOf={nameOf}
            renewals={renewals}
            onRenewed={onRenewed}
            onKept={() => setRenewed((n) => n + 1)}
            onChanged={reread}
            onPrepared={(started) => {
              offerPrepared(started)
              setPrepSignal((prev) => signalPrepared(prev, started))
            }}
          />
        </>
      ) : answer === 'missing' ? (
        // The read says the profile is not there: the page keeps the back link
        // and the id, and says so (26.5).
        <p>{t('instance-profile-gone')}</p>
      ) : answer === 'failed' ? (
        <>
          <p>{t('instance-profile-failed')}</p>
          {/* Read again (23 A3): the page's read, the focus on the h1 once it answers. */}
          <ReadAgain
            onRead={async () => {
              if (await reread()) focusHeading()
            }}
          />
        </>
      ) : (
        <LoadingText text={t('instance-profiles-loading')} />
      )}
      {renameAsking && (
        <SignInDialog onSignedIn={renameSignedIn} onClose={closeRenameAsking} />
      )}
    </>
  )
}

/** The sign-in dialog of one section: the Sign in that opens it gives the focus
 *  back on the close, and a sign-in the dialog kept is the page's to keep, so
 *  the section clears the words the ended session left and reads what it lists
 *  again. */
function useSectionSignIn(
  onRenewed: (session: Session) => boolean,
  onKept: () => void,
) {
  const [asking, setAsking] = useState(false)
  // The Sign in that opened the dialog.
  const fromId = useRef('')
  const back = () => document.getElementById(fromId.current)?.focus()
  return {
    asking,
    /** The Sign in with this DOM id opens the dialog. */
    ask: (controlId: string) => {
      fromId.current = controlId
      setAsking(true)
    },
    close: () => {
      flushSync(() => setAsking(false))
      back()
    },
    signedIn: (session: Session) => {
      const kept = onRenewed(session)
      flushSync(() => {
        setAsking(false)
        if (kept) onKept()
      })
      if (kept) back()
    },
  }
}

/** The section of 26.6: the server profile the instance profile runs, in a
 *  select of the pool's named profiles (90c) with the one in use selected, and
 *  the button that writes the choice. The select alone sends nothing: the button
 *  writes the choice. A refusal that names the field marks the select, says its
 *  words under it and takes the focus there; every other one goes to the
 *  section's alert, with a Sign in when the session ended. A 200 that names
 *  running instances leaves the restart offer (26.12). */
function ServerSection({
  profile,
  server,
  onPool,
  namesAbove,
  nameOf,
  renewals,
  onRenewed,
  onKept,
  onChanged,
}: {
  profile: string
  /** The server profile the file says it runs, '' when it names none. */
  server: string
  /** The pool's rows, as the section's read brought them (98.7, 98.8). */
  onPool: (rows: PoolRow[]) => void
  /** The page's names-failed line and its Read again are up: the picker says none. */
  namesAbove: boolean
  nameOf: NameOf
  renewals: number
  onRenewed: (session: Session) => boolean
  /** The page kept a sign-in this section's dialog answered. */
  onKept: () => void
  /** The profile read again: false when the read brought no record back. */
  onChanged: () => Promise<boolean>
}) {
  const fieldId = useId()
  const names = useNames()
  // The profile a switch wrote, with the `server` it was written over: it
  // stands for `server` until the page's read has caught up (90c, as 90a 90.5).
  const [written, setWritten] = useState<{
    was: string
    profile: string
  } | null>(null)
  // The `server` the page shows now, read by the send's answer (as runsNow in
  // InstanceProfileSection.tsx).
  const serverNow = useRef(server)
  useEffect(() => {
    serverNow.current = server
  })
  // The `server` the stand-in was last checked against: when the page's read
  // moves to another server profile, the stand-in is gone (90a review).
  const [seenServer, setSeenServer] = useState(server)
  if (seenServer !== server) {
    setSeenServer(server)
    setWritten(null)
  }
  // The server profile the section shows it runs (90c).
  const runs =
    written !== null && written.was === server ? written.profile : server
  // The pool: null while the read is awaited, and the words of one that failed.
  const [rows, setRows] = useState<PoolRow[] | null>(null)
  const [failed, setFailed] = useState<{
    text: string
    signIn: boolean
  } | null>(null)
  const [chosen, setChosen] = useState('')
  const [busy, setBusy] = useState(false)
  // The section's one status line, its alert, the words under the select, and
  // the instances the last switch said run this profile (26.12).
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const [error, setError] = useState('')
  // The instances the last switch said run this profile (26.12), and the ones
  // its offer has already sent (56 RO.1).
  const offer = useRestartOffer()
  // The rows the last write left unapplied (30 N2.7).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  const signIn = useSectionSignIn(onRenewed, onKept)

  useEffect(() => {
    let live = true
    readPool().then((answer) => {
      if (!live) return
      if ('failed' in answer) {
        setRows(null)
        setFailed({ text: answer.failed, signIn: answer.signIn })
      } else {
        setRows(answer.rows)
        setFailed(null)
        onPool(answer.rows)
      }
    })
    return () => {
      live = false
    }
  }, [renewals, onPool])

  // The pool's server profiles in its order, the one in use included (90.19);
  // the picker lists the engine of the profile's own server (98.8).
  // A profile that names no server is llama.cpp, as the list's rowOf reads it.
  const serverEngine =
    server === ''
      ? LLAMA
      : (rows ?? []).find((row) => row.id === server)?.engine
  const listed = (rows ?? [])
    .filter((row) => serverEngine === undefined || row.engine === serverEngine)
    .map((row) => row.id)
  const runsListed = runs !== '' && listed.includes(runs)
  const serverName = (id: string) => names.nameOf('server', id)
  // A profile with no name is not offered (28 V2b.3).
  const others = listed.filter((id) => id !== runs && serverName(id) !== null)
  // The select is drawn whenever it would hold an option: the profile in use or
  // a named one (90.19 d, 90.24). A pool of one is drawn like a pool of ten.
  // While the names read is pending nothing is drawn (90.22 names pending).
  const showSelect =
    rows !== null &&
    names.names !== null &&
    listed.some((id) => id === runs || serverName(id) !== null)
  // While the pool is read, nothing of the block under the h2 is drawn (90.19 e).
  const awaiting = rows === null && failed === null
  // When the rest are unnamed too, the names-failed words say why (28 V2b.3).
  const unnamedOthers =
    names.names !== null &&
    listed.some((id) => id !== runs && serverName(id) === null)
  // The profile in use has no name yet (90.19 c).
  const currentUnread =
    runsListed && names.names !== null && serverName(runs) === null
  // The page's own names-failed line is up when its reference is unread: one
  // line only (namesAbove).
  const sectionUnread =
    !namesAbove && (currentUnread || (others.length === 0 && unnamedOthers))
  // An unread name reads name-unread (28 V2b.2).
  const shownOf = (id: string): string =>
    serverName(id) ?? (names.names === null ? '' : t('name-unread'))
  // The select shows the choice, else the profile in use (90.1).
  const shownChoice = chosen !== '' ? chosen : runsListed ? runs : ''
  // The button is on only for a different profile, and never while a write is
  // in flight (90.3).
  const canSwitch = !busy && chosen !== '' && chosen !== runs

  const send = async () => {
    // The button is switched off while the write runs and until there is a
    // choice: a press of such a button sends nothing.
    if (!canSwitch) return
    const chosenId = chosen
    setBusy(true)
    setAlert(null)
    setError('')
    offer.answer([])
    setUnfit([])
    setStatus(t('instance-profile-server-switching'))
    const result = await write(
      `${profilePath(profile)}/server`,
      'PUT',
      { server: chosenId },
      profile,
      {
        'no-server-profile-named': {
          words: (args) => t('api-no-server-profile-named', ...args),
          field: 'server',
        },
        // R9 (26.6): the device rule here names the model, the key and the
        // device, no instance: this page chooses the server profile, so the
        // words say "the chosen server profile".
        'model-profile-device-outside': {
          words: (args) => t('api-instance-profile-device-outside', ...args),
          field: '',
        },
      },
    )
    if (result.ok) {
      // The server the page shows when the answer arrives, not the one the
      // send's render saw (90c): the page may have moved on during the write.
      setWritten({ was: serverNow.current, profile: chosenId })
      setStatus(
        t(
          'instance-profile-server-switched',
          refName(names, 'server', chosenId),
        ),
      )
      setChosen('')
      offer.answer(result.running)
      setUnfit(result.unfit)
      if (!(await onChanged())) {
        // The write worked and the read did not: the section keeps what it
        // shows and says its read failed (section 3, the review).
        setAlert({ text: t('request-failed'), signIn: false })
      }
    } else {
      setStatus('')
      if (result.field === 'server') {
        // The refusal names the select: its words go under it, and the focus
        // moves there once they are rendered.
        flushSync(() => setError(result.text))
        document.getElementById(`${fieldId}-control`)?.focus()
      } else {
        setAlert({ text: result.text, signIn: result.signIn })
      }
    }
    setBusy(false)
  }

  // Beside the switch when its field is drawn, else after the section's rows.
  const fieldDrawn = failed === null && showSelect
  const statusLine = (
    <p role="status" className="save-status">
      {statusWithNames(status, sectionUnread, names.reading)}
    </p>
  )
  const alertLines = (
    <>
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.signIn && (
        <button
          type="button"
          id={`${fieldId}-sign-in`}
          className="secondary"
          onClick={() => signIn.ask(`${fieldId}-sign-in`)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </>
  )

  return (
    <section>
      <h2>{t('instance-profile-server-title')}</h2>
      {/* With no select, the profile it runs as a link to that profile (26.6). */}
      {/* A link with no name yet is not drawn: nothing while the names read is
          pending (90.22 names pending). */}
      {!showSelect &&
        !awaiting &&
        (runs === '' ? (
          <p>{t('instance-server-none')}</p>
        ) : names.names === null ? null : (
          <p>
            <a href={serverProfileHref(runs)}>
              {refName(names, 'server', runs)}
            </a>
          </p>
        ))}
      {failed !== null ? (
        <>
          <p>{failed.text}</p>
          {failed.signIn && (
            <button
              type="button"
              id={`${fieldId}-pool-sign-in`}
              className="secondary"
              onClick={() => signIn.ask(`${fieldId}-pool-sign-in`)}
            >
              {t('session-sign-in')}
            </button>
          )}
        </>
      ) : !showSelect ? null : (
        <div className="field">
          <div className="field-label">
            <label htmlFor={`${fieldId}-control`}>
              {t('instance-profile-server-switch-label')}
            </label>
          </div>
          <div className="field-control">
            <select
              id={`${fieldId}-control`}
              value={shownChoice}
              aria-disabled={busy || undefined}
              aria-invalid={error === '' ? undefined : true}
              aria-describedby={
                error === ''
                  ? `${fieldId}-hint`
                  : `${fieldId}-hint ${fieldId}-error`
              }
              onChange={(e) => {
                // The choice alone sends nothing.
                setChosen(e.target.value)
                setError('')
              }}
            >
              {!runsListed && (
                <option value="">{t('instance-profile-server-choose')}</option>
              )}
              {listed
                .filter((id) => id === runs || serverName(id) !== null)
                .map((id) => (
                  // R8 (26.6): the id alone. The port belongs to an instance
                  // since IP6, and this profile has none: naming one here would
                  // name a port the profile does not have.
                  <option key={id} value={id}>
                    {shownOf(id)}
                  </option>
                ))}
            </select>
            <button
              type="button"
              id={`${fieldId}-switch`}
              className="secondary"
              aria-disabled={canSwitch ? undefined : 'true'}
              onClick={() => void send()}
            >
              {t('instance-profile-server-switch')}
            </button>
            {runsListed && shownChoice !== '' && (
              <a href={serverProfileHref(shownChoice)}>
                {t('instance-profile-server-open')}
              </a>
            )}
          </div>
          <Hint
            id={`${fieldId}-hint`}
            text={t('instance-profile-server-switch-hint')}
            open
          />
          {error !== '' && (
            <FieldError id={`${fieldId}-error`} text={error} alert />
          )}
          {statusLine}
          {alertLines}
        </div>
      )}
      {/* Always mounted, so its effect moves the focus once the names are read
          (28 V2b.1), and its words land in a live region (round 4 F6). After
          the field and its Open link (90.19). */}
      <NamesFailed unread={sectionUnread} />
      {/* The section's one status line, and its alert, with the Sign in the
          session's end asks for after it (26.6). */}
      {!fieldDrawn && statusLine}
      <NotConvergedRows rows={unfit} nameOf={nameOf} />
      {!fieldDrawn && alertLines}
      <RestartOffer
        ids={offer.ids}
        sent={offer.sent}
        nameOf={nameOf}
        renewals={renewals}
        onChanged={onChanged}
        onSent={offer.sentOne}
        onSignIn={signIn.ask}
      />
      {signIn.asking && (
        <SignInDialog onSignedIn={signIn.signedIn} onClose={signIn.close} />
      )}
    </section>
  )
}

/** The section of 26.7 and 26.8: the model entries in the file's order, each row
 *  the id as a link to this profile's entry page, its Placement cell the count
 *  of its keys, and its minus; the add of a model profile the node has and the
 *  remove of one, each leaving the restart offer when the answer names running
 *  instances (26.12). */
function ModelSection({
  profile,
  models,
  pool,
  engine,
  nameOf,
  renewals,
  onRenewed,
  onKept,
  onChanged,
  onPoolReread,
  onPrepared,
}: {
  profile: string
  models: Entry[]
  /** The profile's engine: the add lists that engine's model profiles (98.8). */
  engine: string | undefined
  /** The model profiles of the node, null while the read is awaited. */
  pool: Pool | null
  nameOf: NameOf
  renewals: number
  onRenewed: (session: Session) => boolean
  /** The page kept a sign-in this section's dialog answered. */
  onKept: () => void
  /** The profile read again: false when the read brought no record back. */
  onChanged: () => Promise<boolean>
  /** The model profiles and the names read again (the add's refusal says so). */
  onPoolReread: () => void
  /** A prepare the card started (brief 99.10): the page's panel signal. */
  onPrepared: (started: Started) => void
}) {
  const fieldId = useId()
  const names = useNames()
  const engines = useEngines()
  // A prepare the card has in flight: Escape keeps the form open (99.24).
  const [preparing, setPreparing] = useState(false)
  // The name the card holds, kept while the choice is another group's (99.1).
  const [cardName, setCardName] = useState<{ id: string; text: string } | null>(
    null,
  )
  // The add: open, the model chosen, the words under the select, the add in
  // flight.
  const [adding, setAdding] = useState(false)
  const [chosen, setChosen] = useState('')
  const [error, setError] = useState('')
  const [sending, setSending] = useState(false)
  // The choice as the last commit shows it: a start's answer that comes later
  // reads it, and resets the form only while it is still the started profile.
  const chosenNow = useRef('')
  useEffect(() => {
    chosenNow.current = chosen
  })
  // The add's name (88.2): the typed text, and whether the user has typed in
  // the field; until then the field shows the suggestion (88.1), and the words
  // under it (88.4).
  const [name, setName] = useState('')
  const [typed, setTyped] = useState(false)
  // The name the last add sent (88.2): the field keeps it through the send and
  // after a refusal, until the model choice changes or the add succeeds.
  const [sentName, setSentName] = useState<string | null>(null)
  const [nameError, setNameError] = useState('')
  // The add's Start from (81, 88.10): the choice, the Shadow of this profile
  // the copy takes (its id), and the words under the copy select.
  const [source, setSource] = useState<Source>('first')
  const [from, setFrom] = useState('')
  const [fromError, setFromError] = useState('')
  // The add in flight, read by the press. A ref, set before the write is sent:
  // the state lands on the next render, so two presses in one go would each see
  // `sending` false and send the same model twice (the review's fourth
  // finding, as the switch has it for its button, 26.6).
  const inFlight = useRef(false)
  // The remove: the row asked about, the delete in flight, and the refusal the
  // confirm answers with (22 D4.7).
  const [removing, setRemoving] = useState<string | null>(null)
  const [deleting, setDeleting] = useState(false)
  // A second press of the confirm before the render of the first one sees the
  // state it set, so the guard is a ref (88 review, decision 8).
  const removeInFlight = useRef(false)
  const [confirmAlert, setConfirmAlert] = useState<{
    text: string
    signIn: boolean
  } | null>(null)
  // The section's one status line, its alert, and the instances the last write
  // said run this profile (26.12).
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The instances the last write said run this profile (26.12), and the ones
  // its offer has already sent (56 RO.1).
  const offer = useRestartOffer()
  // The rows the last write left unapplied (30 N2.7).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  const signIn = useSectionSignIn(onRenewed, onKept)
  // Add another Shadow (88.12 to 88.16): the row whose form is open, the words
  // under its name, the status line the write says, the write in flight (a ref,
  // read by a press before the state lands), and the form's alert.
  const [anotherOf, setAnotherOf] = useState<string | null>(null)
  const [anotherError, setAnotherError] = useState('')
  const [anotherAlert, setAnotherAlert] = useState<{
    text: string
    signIn: boolean
  } | null>(null)
  const [anotherStatus, setAnotherStatus] = useState('')
  const [anotherBusy, setAnotherBusy] = useState(false)
  const anotherInFlight = useRef(false)
  // One write at a time (88.4, 88.8, 88.13): while any of the three runs, every
  // opener, Add button and Confirm is inert.
  const writing = deleting || sending || anotherBusy

  const listed = models.map((entry) => entry.id)
  const strata = engine === STRATA
  // The add lists every named model profile (88.2: a model this profile serves
  // is offered again, as a Shadow), in the pool's order; a profile with no name
  // is not offered (28 V2b.3).
  const left =
    pool !== null && 'ids' in pool
      ? pool.ids.filter(
          (id) =>
            names.nameOf('model', id) !== null &&
            (engine === undefined || pool.engines[id]?.includes(engine)),
        )
      : []
  // The add says names-failed when a pool entry is unnamed (28 V2b.3, 88a D1).
  const unnamedLeft =
    pool !== null &&
    'ids' in pool &&
    names.names !== null &&
    pool.ids.some((id) => names.nameOf('model', id) === null)
  const nameOfModel = (id: string) => refName(names, 'model', id)
  // The second group of a Strata add (99.1): the llama.cpp model profiles with no
  // Strata form, offered to prepare for Strata (MP121.5); only on a node that
  // runs two engines (98.11).
  const prepareIds =
    strata && engines.ids.length >= 2 && pool !== null && 'ids' in pool
      ? pool.ids.filter(
          (id) =>
            pool.engines[id]?.includes(LLAMA) &&
            !pool.engines[id]?.includes(STRATA),
        )
      : []
  const choosingPrepare = prepareIds.includes(chosen)
  // 90.12: the Model line's words, split on the link they hold.
  const [modelBefore, modelAfter] = t(
    'instance-profile-model-inline',
    '{0}',
  ).split('{0}')
  /** A row's name: its own; a Shadow with none reads name-unread, any other row the original's (a reply with no name). */
  const rowName = (entry: Entry) =>
    entry.name
      ? entry.name
      : entry.shadowOf !== undefined
        ? t('name-unread')
        : nameOfModel(entry.id)
  /** The name of the row `id` names, in the words that name a row. */
  const labelOf = (id: string) => {
    const entry = models.find((one) => one.id === id)
    return entry ? rowName(entry) : nameOfModel(id)
  }
  // The name the field shows: what the user typed, else the suggestion for the
  // chosen model among this profile's own rows (88.1).
  const suggested =
    chosen === ''
      ? ''
      : suggestShadowName(
          names.nameOf('model', chosen) ?? chosen,
          models.map(rowName),
        )
  const shownName = typed ? name : (sentName ?? suggested)
  // The copy choice lists this profile's rows by their names (88.10).
  const copyOptions = models.map((entry) => ({
    id: entry.id,
    name: rowName(entry),
  }))

  /** The add's choice back to rest: no model, the defaults radio, the name
   *  suggested again, no words. */
  function resetAdd() {
    setChosen('')
    setError('')
    setSource('first')
    setFrom('')
    setFromError('')
    setName('')
    setTyped(false)
    setSentName(null)
    setNameError('')
    setCardName(null)
  }

  /** The `+`: the form opens with its choice at rest, and an open Add another
   *  Shadow form goes (88.13: one form at a time). */
  function openAdd() {
    flushSync(() => {
      closeAnotherForm()
      setAdding(true)
      resetAdd()
    })
    // The form opens below the fold on a long page: bring it into view, the
    // focus staying on the + (brief 115, CT115.6).
    revealForm(
      document.querySelector(`form[aria-labelledby="${fieldId}-add-title"]`),
    )
  }

  /** The add's Cancel, and Escape: the form goes with its choice and its
   *  check's words (81.8), and the focus returns to the `+` (88.28). */
  function closeAdd() {
    if (sending) return
    flushSync(() => {
      resetAdd()
      setAdding(false)
    })
    document.getElementById(ADD_ID)?.focus()
  }

  /** The add (88.4, 88.5): the model chosen and the name the field shows go to
   *  the record, with this profile's Shadow the copy takes when the copy radio is
   *  checked. The form stays open on the model added, its name the next free one
   *  (88.2), and the focus stays on Add. */
  const add = async () => {
    if (inFlight.current || deleting || anotherBusy) return
    if (chosen === '') {
      // A page check: the select is marked, described by the words, and takes
      // the focus once they are rendered; nothing is sent.
      flushSync(() => setError(t('field-error-choose')))
      document.getElementById(`${fieldId}-add-control`)?.focus()
      return
    }
    const sent = shownName.trim()
    if (sent === '') {
      // 88.4: nothing is sent; the field is marked and takes the focus.
      flushSync(() => setNameError(t('field-error-required')))
      document.getElementById(`${fieldId}-add-name`)?.focus()
      return
    }
    // The copy only when the copy radio is checked: a kept choice behind the
    // defaults radio posts nothing (brief 81 1.4).
    const copyFrom =
      source === 'copy' && from !== ''
        ? (copyOptions.find((option) => option.id === from) ?? null)
        : null
    if (source === 'copy' && copyFrom === null) {
      // The same check under the copy select (81.5).
      flushSync(() => setFromError(t('field-error-choose')))
      document.getElementById(`${fieldId}-add-copy`)?.focus()
      return
    }
    const model = chosen
    // The configuration a Strata add finds on, which the status names (98d.5).
    const holding = strata ? models.find(counted) : undefined
    inFlight.current = true
    setSending(true)
    setAlert(null)
    setStatus(t('instance-profile-shadow-adding'))
    setNameError('')
    // The name the field shows is kept as sent: a refusal leaves it there, and
    // only the next model choice gives the field the suggestion again.
    setSentName(shownName)
    offer.answer([])
    setUnfit([])
    const result = await post(
      modelsPath(profile),
      copyFrom === null
        ? { model, name: sent }
        : { model, name: sent, fromProfile: profile, fromModel: copyFrom.id },
      profile,
      {
        'profile-name-taken': {
          words: () => t('instance-profile-shadow-name-taken', sent),
          field: 'name',
          reread: true,
          byKey: true,
        },
        'invalid-model-profile-id': {
          words: () => t('api-invalid-model-profile-id', sent),
          field: 'name',
          byKey: true,
        },
        // The model profile was deleted elsewhere: the names and the pool are
        // read again, and the select says so.
        'no-model-profile-named': {
          words: () => t('api-no-model-profile-named'),
          field: 'model',
          reread: true,
          byKey: true,
        },
        // Brief 44 (DW6b): a write that asks for a download the instance cannot
        // write: the model profile, the instance by name, the folder, the
        // account. The section's alert shows it; no field is marked.
        'models-dir-not-writable': {
          words: (args) =>
            reasonWords({ key: 'models-dir-not-writable', args }, nameOf),
          field: '',
        },
        // 81 (brief 81 1.4): the copy source refusals name the `from` field.
        'no-instance-profile-named': {
          words: () => t('api-no-instance-profile-named'),
          field: 'from',
        },
        'no-instance-profile-model': {
          words: () => t('api-no-instance-profile-model', copyFrom?.name ?? ''),
          field: 'from',
          byKey: true,
        },
      },
      { needId: true, refused503: true },
    )
    if (result.ok) {
      // A Strata add answers switched off while a configuration is on (98d.5): the
      // status names the new one and the one on, and the row shows switched off.
      const made =
        isRecord(result.body) && typeof result.body.name === 'string'
          ? result.body.name
          : sent
      const addedOff =
        holding !== undefined &&
        isRecord(result.body) &&
        result.body.enabled === false
      setStatus(
        addedOff
          ? t('instance-profile-strata-added-off', made, rowName(holding))
          : copyFrom === null
            ? t('instance-profile-model-added', sent)
            : t('instance-profile-model-added-copied', sent, copyFrom.name),
      )
      setTyped(false)
      setName('')
      setSentName(null)
      offer.answer(result.running)
      setUnfit(result.unfit)
      if (!(await onChanged()))
        setAlert({ text: t('request-failed'), signIn: false })
    } else {
      // Every refusal and an unknown outcome ends the send: the status says
      // Adding no longer (88.4).
      setStatus('')
      if (result.unknown) {
        // 504, or a create answered with no id: the Shadow may or may not exist.
        setAlert({
          text: t('instance-profile-shadow-add-unknown'),
          signIn: false,
        })
      } else if (result.field === 'name') {
        // The name is refused: the field is marked, and takes the focus.
        flushSync(() => setNameError(result.text))
        document.getElementById(`${fieldId}-add-name`)?.focus()
      } else if (result.field === 'model') {
        // The refusal names the select: it is marked, described, and takes the
        // focus; the form stays with its choice.
        flushSync(() => setError(result.text))
        document.getElementById(`${fieldId}-add-control`)?.focus()
      } else if (result.field === 'from') {
        // 81 (brief 81 1.4): the refusal names the copy source: its words go
        // under the copy select, which is marked and takes the focus.
        flushSync(() => setFromError(result.text))
        document.getElementById(`${fieldId}-add-copy`)?.focus()
      } else {
        setAlert({ text: result.text, signIn: result.signIn })
      }
      // The refusals that say the page is behind, and an unknown outcome, read
      // the record (and the names and the pool) again.
      if (result.reread || result.unknown) {
        onPoolReread()
        void names.read()
        if (!(await onChanged()))
          setAlert((now) => now ?? { text: t('request-failed'), signIn: false })
      }
    }
    inFlight.current = false
    setSending(false)
  }

  /** The remove of `model`: the row leaves with the read, and the focus goes to
   *  the next row's link, the add when it was the last (26.8). */
  const remove = async (model: string) => {
    if (writing || removeInFlight.current) return
    removeInFlight.current = true
    const next = listed[listed.indexOf(model) + 1] ?? null
    setDeleting(true)
    setAlert(null)
    setStatus('')
    offer.answer([])
    setUnfit([])
    setConfirmAlert(null)
    const result = await write(
      modelPath(profile, model),
      'DELETE',
      null,
      profile,
      {
        'no-instance-profile-model': {
          words: (args) => t('api-no-instance-profile-model', ...args),
          field: '',
          // The review: the 404 says the entry is not on the manager, so the
          // row on the screen is stale: the read shows the file.
          reread: true,
        },
      },
    )
    if (result.ok) {
      setRemoving(null)
      setStatus(t('instance-profile-model-removed', labelOf(model)))
      offer.answer(result.running)
      setUnfit(result.unfit)
      const kept = await onChanged()
      if (kept) {
        // The read is in and rendered: the focus goes to the row that follows
        // the one that went, and to the add when the list is empty now (26.8).
        const to = next
          ? document.getElementById(`${rowId(next)}-link`)
          : document.getElementById(ADD_ID)
        to?.focus()
      } else {
        // The write worked and the read did not: the page keeps the rows it
        // shows and this section says its read failed (section 3, the review).
        setAlert({ text: t('request-failed'), signIn: false })
      }
    } else if (result.reread) {
      // The 404 says the entry is not on the manager: the words go on the
      // section's own line, where they stay when the read takes the row the
      // confirm asks about, and the record is read again (section 3).
      setAlert({ text: result.text, signIn: result.signIn })
      setConfirmAlert(null)
      if (!(await onChanged()))
        setAlert((now) => now ?? { text: t('request-failed'), signIn: false })
    } else {
      // The confirm keeps the words where the remove was asked, with a Sign in
      // when the session ended (22 D4.7).
      setConfirmAlert({ text: result.text, signIn: result.signIn })
    }
    removeInFlight.current = false
    setDeleting(false)
  }

  /** The minus: the confirm opens in place after the row. The line above the
   *  table is this remove's too, so an older refusal's words go (22 D4
   *  review D4). */
  function openRemove(model: string) {
    if (writing) return
    flushSync(() => {
      closeAnotherForm()
      resetAdd()
      setAdding(false)
      setRemoving(model)
    })
    setConfirmAlert(null)
    setStatus('')
    setAlert(null)
  }

  /** Takes the open Add another Shadow form away with its words (88.13: one
   *  form at a time); the focus does not move. */
  function closeAnotherForm() {
    setAnotherOf(null)
    setAnotherError('')
    setAnotherAlert(null)
    setAnotherStatus('')
  }

  /** Cancel, Escape, or the minus pressed again: the confirm goes and the focus
   *  returns to the minus (22 D4.4). */
  function closeRemove(model: string) {
    if (deleting) return
    flushSync(() => {
      setRemoving(null)
      setConfirmAlert(null)
    })
    document.getElementById(`${rowId(model)}-minus`)?.focus()
  }

  /** The model profile a row is a Shadow of (88.6); an entry with no `shadowOf`
   *  is keyed by its model id. */
  const originalOf = (entry: Entry) =>
    entry.shadowOf === undefined
      ? { id: entry.id, name: nameOfModel(entry.id) }
      : {
          id: entry.shadowOf.id,
          name: entry.shadowOf.name || nameOfModel(entry.shadowOf.id),
        }

  /** Add another Shadow of a row (88.13): its form opens after the row, the row's
   *  remove confirm goes, and one form is open at a time. */
  function openAnother(model: string) {
    if (writing || anotherOf === model) return
    flushSync(() => {
      setRemoving(null)
      setConfirmAlert(null)
      setAdding(false)
      resetAdd()
      setAnotherError('')
      setAnotherAlert(null)
      setAnotherStatus('')
      setAnotherOf(model)
    })
  }

  /** Cancel, or Escape: the form goes and the focus returns to the row's Add
   *  another Shadow button (88.13). Nothing goes while the write runs. */
  function closeAnother() {
    if (anotherInFlight.current || anotherOf === null) return
    const row = anotherOf
    flushSync(() => {
      setAnotherOf(null)
      setAnotherError('')
      setAnotherAlert(null)
      setAnotherStatus('')
    })
    document.getElementById(`${rowId(row)}-another`)?.focus()
  }

  /** The write of Add another Shadow (88.14, 88.15): one POST of the Shadow, its
   *  model the row's original and its copy source the row itself. The form closes
   *  on success and the focus goes to the new row; a refusal keeps the form open
   *  with its name. */
  const addAnother = async (entry: Entry, typed: string) => {
    if (anotherInFlight.current || deleting || sending) return
    const name = typed.trim()
    if (name === '') {
      // 88.15: nothing is sent; the field is marked and takes the focus.
      flushSync(() => setAnotherError(t('field-error-required')))
      document.getElementById(`${rowId(entry.id)}-another-name`)?.focus()
      return
    }
    const original = originalOf(entry)
    const sourceName = rowName(entry)
    anotherInFlight.current = true
    flushSync(() => {
      setAnotherBusy(true)
      setAnotherError('')
      setAnotherAlert(null)
      setAnotherStatus(t('instance-profile-shadow-adding'))
    })
    setStatus('')
    setAlert(null)
    offer.answer([])
    setUnfit([])
    const result = await post(
      modelsPath(profile),
      { model: original.id, name, fromProfile: profile, fromModel: entry.id },
      profile,
      {
        'profile-name-taken': {
          words: () => t('instance-profile-shadow-name-taken', name),
          field: 'name',
          reread: true,
          byKey: true,
        },
        'invalid-model-profile-id': {
          words: () => t('api-invalid-model-profile-id', name),
          field: 'name',
          byKey: true,
        },
        // The model profile was deleted elsewhere: the form says so, and the
        // names and the pool are read again (88.14).
        'no-model-profile-named': {
          words: () => t('api-no-model-profile-named'),
          field: '',
          reread: true,
          byKey: true,
        },
        // Brief 44 (DW6b): the instance cannot write the download's folder; the
        // form's alert says why.
        'models-dir-not-writable': {
          words: (args) =>
            reasonWords({ key: 'models-dir-not-writable', args }, nameOf),
          field: '',
        },
        'no-instance-profile-named': {
          words: () => t('api-no-instance-profile-named'),
          field: '',
        },
        'no-instance-profile-model': {
          words: () => t('api-no-instance-profile-model', sourceName),
          field: '',
          byKey: true,
        },
      },
      { needId: true, refused503: true },
    )
    if (result.ok) {
      const made =
        isRecord(result.body) && typeof result.body.id === 'string'
          ? result.body.id
          : ''
      flushSync(() => {
        setAnotherOf(null)
        setAnotherError('')
        setAnotherAlert(null)
        setAnotherStatus('')
      })
      setStatus(t('instance-profile-model-added-copied', name, sourceName))
      offer.answer(result.running)
      setUnfit(result.unfit)
      if (!(await onChanged()))
        setAlert({ text: t('request-failed'), signIn: false })
      // The new row is on the screen when the read gave it; when the read
      // failed, the focus stays where the add was asked, on the source row's
      // Add another Shadow button (88 review, decision 9).
      const link = document.getElementById(`${rowId(made)}-link`)
      if (link) link.focus()
      else document.getElementById(`${rowId(entry.id)}-another`)?.focus()
    } else {
      setAnotherStatus('')
      if (result.unknown) {
        // 504, or a create answered with no id: the Shadow may or may not exist.
        setAnotherAlert({
          text: t('instance-profile-shadow-add-unknown'),
          signIn: false,
        })
      } else if (result.field === 'name') {
        // The name is refused: the field is marked, and takes the focus.
        flushSync(() => setAnotherError(result.text))
        document.getElementById(`${rowId(entry.id)}-another-name`)?.focus()
      } else {
        setAnotherAlert({ text: result.text, signIn: result.signIn })
      }
      // The refusals that say the page is behind, and an unknown outcome, read
      // the record (and the names and the pool) again.
      if (result.reread || result.unknown) {
        onPoolReread()
        void names.read()
        if (!(await onChanged()))
          setAnotherAlert(
            (now) => now ?? { text: t('request-failed'), signIn: false },
          )
      }
    }
    anotherInFlight.current = false
    setAnotherBusy(false)
  }

  // The switches (brief 96): the state a write set, which the rows show until
  // the page reads the models again (96.7); a read gives new models and so
  // clears them. The rows whose write is out are held (96.4), and a second
  // toggle of such a row waits, read from the ref before the state lands.
  const headingRef = useRef<HTMLHeadingElement>(null)
  const [flips, setFlips] = useState<Record<string, boolean>>({})
  const [seenModels, setSeenModels] = useState(models)
  if (seenModels !== models) {
    setSeenModels(models)
    setFlips({})
  }
  const [switching, setSwitching] = useState<string[]>([])
  const switchInFlight = useRef(new Set<string>())
  const shownOn = (entry: Entry) => flips[entry.id] ?? entry.enabled
  // The one-model rule of a Strata profile (98d.4): the configuration this page
  // counts as on holds the others. A turn-on whose write is out is not counted
  // yet (the rule takes hold when the write answers); a turn-off counts at once.
  const counted = (entry: Entry) =>
    shownOn(entry) &&
    !(switching.includes(entry.id) && flips[entry.id] === true)
  const holder = strata ? models.find(counted) : undefined
  const held = (entry: Entry) => holder !== undefined && !counted(entry)
  const holderName = holder === undefined ? '' : rowName(holder)

  /** One switch's write (96.4): the asked state shows at once, the answer
   *  leaves it, and a refusal puts back the state the row showed before. */
  const toggle = async (entry: Entry, on: boolean) => {
    if (switchInFlight.current.has(entry.id)) return
    if (on && held(entry)) return
    const was = shownOn(entry)
    const name = rowName(entry)
    switchInFlight.current.add(entry.id)
    setSwitching((ids) => [...ids, entry.id])
    setFlips((f) => ({ ...f, [entry.id]: on }))
    offer.answer([])
    setUnfit([])
    setAlert(null)
    setStatus(
      on
        ? t('instance-profile-model-enabling', name)
        : t('instance-profile-model-disabling', name),
    )
    const result = await setEntryEnabled(profile, entry.id, on).then(
      (reply) =>
        writtenOf(reply, profile, {
          'no-instance-profile-model': {
            words: () => t('api-no-instance-profile-model', name),
            field: '',
            // The 404 says the entry is gone: the page reads the models again.
            reread: true,
          },
          'instance-profile-model-several': {
            words: () => t('api-instance-profile-model-several'),
            field: '',
          },
          // 98d.6: a second configuration on, from another tab or a file: the
          // page reads the profile again, and the switches are as read.
          'strata-one-model': {
            words: () => t('api-strata-one-model'),
            field: '',
            reread: true,
          },
        }),
      () => ({ ok: false as const, ...FAILED }),
    )
    if (result.ok) {
      setStatus(
        on
          ? t('instance-profile-model-enabled-done', name)
          : t('instance-profile-model-disabled-done', name),
      )
      offer.answer(result.running)
      setUnfit(result.unfit)
    } else {
      setStatus('')
      // Put the row back only while the state it shows is still this write's:
      // a read that brought new models cleared the flips (96.9).
      setFlips((f) => (f[entry.id] === on ? { ...f, [entry.id]: was } : f))
      setAlert({ text: result.text, signIn: result.signIn })
      document.getElementById(`${rowId(entry.id)}-enabled`)?.focus()
      if (result.reread) {
        // The row may be gone with the read: the focus goes to the Models
        // heading then, never to the body.
        const kept = await onChanged()
        headingRef.current?.focus()
        if (!kept)
          setAlert((now) => now ?? { text: t('request-failed'), signIn: false })
      }
    }
    switchInFlight.current.delete(entry.id)
    setSwitching((ids) => ids.filter((id) => id !== entry.id))
  }

  /** A row's switch (96.4, brief 96); a Strata row's is held by the rule (98d.4). */
  const switchOf = (entry: Entry) => (
    <span className="check">
      <input
        type="checkbox"
        role="switch"
        id={`${rowId(entry.id)}-enabled`}
        aria-label={t('instance-profile-model-enabled-switch', rowName(entry))}
        checked={shownOn(entry)}
        aria-disabled={
          switching.includes(entry.id) || (strata && held(entry)) || undefined
        }
        aria-describedby={
          strata && held(entry) ? `${rowId(entry.id)}-one-model` : undefined
        }
        onChange={(e) => void toggle(entry, e.target.checked)}
      />
      <span aria-hidden="true">
        {shownOn(entry)
          ? t('instance-profile-model-enabled-on')
          : t('instance-profile-model-enabled-off')}
      </span>
    </span>
  )

  const showTable = models.length > 0

  return (
    <section>
      <h2 ref={headingRef} tabIndex={-1}>
        {t('instance-profile-models-title')}
      </h2>
      <p className="intro">{t('instance-profile-models-intro')}</p>
      {strata && (
        <p className="muted">{t('instance-profile-strata-one-model')}</p>
      )}
      {strata && models.filter(counted).length > 1 && (
        <p className="notice">
          <Icon name="triangle-alert" />
          {t('api-strata-one-model')}
        </p>
      )}
      {/* With no entry the section says so in place of a table (26.7), the add
          following the line. The row of a remove leaving goes with the read, so
          an emptied list leaves this line and no table of heads over nothing
          (section 3, the review). */}
      {!showTable && <p>{t('instance-profile-models-empty')}</p>}
      {showTable && (
        <div className="table-scroll">
          <table className="instance-profile-models">
            <thead>
              <tr>
                <th scope="col">{t('instance-profile-models-column-name')}</th>
                <th scope="col">{t('instance-profile-models-column-model')}</th>
                <th scope="col">
                  {t('instance-profile-models-column-placement')}
                </th>
                <th scope="col">
                  {t('instance-profile-models-column-enabled')}
                </th>
                {/* The column of the row's actions (22 D4.23): its word is for
                    a reader, so the column is announced; the eye sees no
                    heading over an icon. */}
                <th scope="col">
                  <span className="visually-hidden">
                    {t('profiles-column-actions')}
                  </span>
                </th>
              </tr>
            </thead>
            <tbody>
              {models.map((entry) => (
                <Fragment key={entry.id}>
                  <tr data-enabled={shownOn(entry) ? 'true' : 'false'}>
                    <td>
                      <a
                        id={`${rowId(entry.id)}-link`}
                        href={instanceProfileModelHref(profile, entry.id)}
                      >
                        {rowName(entry)}
                      </a>
                      {/* 90.12: below 640 px the Model line and the Placement text
                          fold under the name (index.css); from 640 px they are
                          hidden and the columns show. */}
                      <span className="model-inline">
                        {modelBefore}
                        <a href={modelProfileHref(originalOf(entry).id)}>
                          {originalOf(entry).name}
                        </a>
                        {modelAfter}
                      </span>
                      {/* Brief 87.4: the same Placement text under the name; its
                          lead is the column's word. */}
                      <span className="placement-inline">
                        <span className="visually-hidden">
                          {`${t('instance-profile-models-column-placement')}: `}
                        </span>
                        {placementCell(entry, strata)}
                      </span>
                    </td>
                    <td>
                      <a href={modelProfileHref(originalOf(entry).id)}>
                        {originalOf(entry).name}
                      </a>
                    </td>
                    <td>{placementCell(entry, strata)}</td>
                    <td>
                      {strata ? (
                        <OneModelHint
                          held={held(entry)}
                          reason={t('strata-one-model-tip', holderName)}
                        >
                          {switchOf(entry)}
                        </OneModelHint>
                      ) : (
                        switchOf(entry)
                      )}
                      {strata && held(entry) && (
                        <span
                          id={`${rowId(entry.id)}-one-model`}
                          className="visually-hidden"
                          hidden
                        >
                          {t('strata-one-model-tip', holderName)}
                        </span>
                      )}
                    </td>
                    <td>
                      <button
                        type="button"
                        id={`${rowId(entry.id)}-another`}
                        className="ot-add ot-another"
                        aria-expanded={anotherOf === entry.id}
                        aria-disabled={writing || undefined}
                        title={t(
                          'instance-profile-shadow-another-row',
                          originalOf(entry).name,
                        )}
                        onClick={() => {
                          if (anotherOf === entry.id)
                            document
                              .getElementById(`${rowId(entry.id)}-another-name`)
                              ?.focus()
                          else openAnother(entry.id)
                        }}
                      >
                        <Icon name="copy" />
                        <span className="visually-hidden">
                          {t(
                            'instance-profile-shadow-another-row',
                            originalOf(entry).name,
                          )}
                        </span>
                      </button>
                      <RowDelete
                        domId={`${rowId(entry.id)}-minus`}
                        name={t(
                          'instance-profile-models-remove-row',
                          rowName(entry),
                        )}
                        // A model profile an instance runs is removable here
                        // (26.8): only this profile's entry goes.
                        reason={null}
                        disabled={false}
                        busy={deleting || anotherBusy || sending}
                        open={removing === entry.id}
                        onPress={() => openRemove(entry.id)}
                        // R6: the row removes the entry, the model profile
                        // stays: the minus, not the can of a list delete.
                        icon="minus"
                      />
                    </td>
                  </tr>
                  {removing === entry.id && (
                    // The confirm in place, right after the row it asks about
                    // (22 D4.4): the question that names the row, the red verb
                    // then Cancel, the alert where the refusal answers.
                    <ConfirmRow
                      columns={5}
                      question={t(
                        'instance-profile-models-remove-question',
                        rowName(entry),
                      )}
                      verb={t('instance-profile-models-remove')}
                      // R10: the row removes an entry, the model profile
                      // stays, so the running line says a remove, not a delete.
                      status={
                        deleting ? t('instance-profile-model-removing') : ''
                      }
                      alert={confirmAlert}
                      running={writing}
                      onConfirm={() => void remove(entry.id)}
                      onCancel={() => closeRemove(entry.id)}
                      onSignIn={() => signIn.ask('session-sign-in')}
                    />
                  )}
                  {anotherOf === entry.id && (
                    // The form in place, after its row (88.13): its name is
                    // prefilled with the next free name of the original.
                    <AnotherRow
                      rowDomId={rowId(entry.id)}
                      original={originalOf(entry).name}
                      source={rowName(entry)}
                      prefill={suggestShadowName(
                        originalOf(entry).name,
                        models.map(rowName),
                      )}
                      busy={writing}
                      status={anotherStatus}
                      error={anotherError}
                      alert={anotherAlert}
                      onAdd={(typed) => void addAnother(entry, typed)}
                      onCancel={closeAnother}
                      onSignIn={() => signIn.ask(`${rowId(entry.id)}-another`)}
                    />
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {/* 96.12: a standing fact after the table, not an alert or a live region. */}
      {showTable && models.every((entry) => !shownOn(entry)) && (
        <p>{t('instance-profile-models-all-disabled')}</p>
      )}
      {/* The add, after the table's place (26.8): the button opens the form;
          Cancel and Escape close it, and a press while the form is open leaves
          it as it is (81.8). */}
      <button
        type="button"
        id={ADD_ID}
        className="ot-add"
        aria-expanded={adding}
        aria-disabled={writing || undefined}
        onClick={() => {
          if (!adding && !writing) openAdd()
        }}
      >
        <Icon name="plus" />
        <span className="visually-hidden">
          {t('instance-profile-models-add')}
        </span>
      </button>
      {adding && (
        <form
          className="form-in-place"
          aria-labelledby={`${fieldId}-add-title`}
          onSubmit={(e) => {
            e.preventDefault()
            // A prepare is chosen: its card starts, not the add (99.1).
            if (choosingPrepare) return
            void add()
          }}
          onKeyDown={(e) => {
            // Escape closes the form, as Cancel does; not while the add runs.
            if (e.key === 'Escape' && !sending && !preparing) closeAdd()
          }}
        >
          <h3 id={`${fieldId}-add-title`}>
            {t('instance-profile-models-add-title')}
          </h3>
          {/* Always mounted, so its effect moves the focus once the names are read
              (28 V2b.1). */}
          <p role="status">
            {statusWithNames('', left.length === 0 && unnamedLeft)}
          </p>
          {/* The prepare card has no row: Read again stays above it. */}
          {choosingPrepare && (
            <NamesFailed unread={left.length === 0 && unnamedLeft} />
          )}
          {pool === null ? (
            <LoadingText text={t('instance-models-loading')} />
          ) : 'failed' in pool ? (
            <>
              <p>{pool.failed}</p>
            </>
          ) : left.length === 0 && prepareIds.length === 0 ? (
            // No named model profile exists in the pool: the form says so,
            // with the way to create one, and the add stays (26.8). When the
            // unlisted ones are unnamed, the names-failed line above says why
            // instead (28 V2b.3).
            unnamedLeft ? null : (
              <>
                <p>{t('instance-profile-models-add-none')}</p>
                <p>
                  <a href="#/profiles/model">{t('nav-model-profiles')}</a>
                </p>
              </>
            )
          ) : (
            <div className="field">
              <div className="field-label">
                <label htmlFor={`${fieldId}-add-control`}>
                  {t('instance-profile-models-add-label')}
                </label>
              </div>
              <div className="field-control">
                <select
                  id={`${fieldId}-add-control`}
                  value={chosen}
                  aria-disabled={sending || preparing || undefined}
                  aria-invalid={error === '' ? undefined : true}
                  aria-describedby={
                    error === '' ? undefined : `${fieldId}-add-error`
                  }
                  onChange={(e) => {
                    // A prepare in flight holds the choice (99.10).
                    if (preparing) return
                    setChosen(e.target.value)
                    setError('')
                    setSentName(null)
                  }}
                >
                  <option value="">
                    {t('instance-profile-models-add-choose')}
                  </option>
                  {prepareIds.length > 0 ? (
                    <>
                      {left.length > 0 && (
                        <optgroup label={t('prepare-group-ready')}>
                          {left.map((id) => (
                            <option key={id} value={id}>
                              {nameOfModel(id)}
                            </option>
                          ))}
                        </optgroup>
                      )}
                      <optgroup label={t('prepare-group-prepare')}>
                        {prepareIds.map((id) => (
                          <option key={id} value={id}>
                            {names.nameOf('model', id) ?? id}
                          </option>
                        ))}
                      </optgroup>
                    </>
                  ) : (
                    left.map((id) => (
                      <option key={id} value={id}>
                        {nameOfModel(id)}
                      </option>
                    ))
                  )}
                </select>
                {/* The words under the select: the field is one flex row that
                    wraps, and `.field-control .field-error` gives the line a
                    row of its own, so the refusal the select answers sits
                    right under it at every width (the designer's advice with
                    the IP6b review). */}
                {error !== '' && (
                  <FieldError id={`${fieldId}-add-error`} text={error} alert />
                )}
              </div>
            </div>
          )}
          {/* Choosing a llama.cpp profile of the second group puts the prepare
              card in the form's place (99.1); the rest of the form comes back
              with a Strata choice. */}
          {choosingPrepare && (
            <StrataPrepare
              key={chosen}
              profile={chosen}
              name={names.nameOf('model', chosen) ?? chosen}
              instance={{
                id: profile,
                name: names.nameOf('instance', profile) ?? profile,
              }}
              onCancel={closeAdd}
              keptName={cardName?.id === chosen ? cardName.text : undefined}
              onNameTyped={(text) => setCardName({ id: chosen, text })}
              onPrepared={(started) => {
                if (started !== null && chosenNow.current === chosen)
                  flushSync(() => {
                    resetAdd()
                    setAdding(false)
                  })
                onPrepared(started)
              }}
              onBusy={setPreparing}
            />
          )}
          {/* The Start from choice and the copy picker (81): with a named
              pair the fieldset offers the two sources and CopyField the
              pairs, mounted behind `hidden` while the defaults is checked
              so the pair survives a switch; with none, the form is what it
              is today. Only the select branch has a choice to make. */}
          {left.length > 0 && chosen !== '' && !choosingPrepare && (
            <div className="field">
              <div className="field-label">
                <label htmlFor={`${fieldId}-add-name`}>
                  {t('instance-profile-shadow-name')}
                </label>
              </div>
              <div className="field-control">
                <input
                  id={`${fieldId}-add-name`}
                  type="text"
                  className="mono"
                  spellCheck={false}
                  autoComplete="off"
                  value={shownName}
                  aria-invalid={nameError === '' ? undefined : true}
                  aria-describedby={
                    nameError === ''
                      ? `${fieldId}-add-name-hint`
                      : `${fieldId}-add-name-hint ${fieldId}-add-name-error`
                  }
                  onChange={(e) => {
                    setName(e.target.value)
                    setTyped(true)
                    setNameError('')
                  }}
                />
                <Hint
                  id={`${fieldId}-add-name-hint`}
                  text={t('instance-profile-shadow-name-hint')}
                  open
                />
                {nameError !== '' && (
                  <FieldError
                    id={`${fieldId}-add-name-error`}
                    text={nameError}
                    alert
                  />
                )}
              </div>
            </div>
          )}
          {/* The Start from choice and the copy picker (81, 88.10): the copy
              takes one of this profile's rows, so the choice is offered with
              any row to copy; CopyField stays mounted behind `hidden` while the
              defaults is checked, so the choice survives a switch. */}
          {left.length > 0 && models.length > 0 && !choosingPrepare && (
            <StartFromRadios
              id={`${fieldId}-add-source`}
              source={source}
              onSource={setSource}
              firstLabel={
                strata
                  ? t('instance-profile-models-source-defaults-strata')
                  : t('instance-profile-models-source-defaults')
              }
              copyLabel={t('instance-profile-models-source-copy')}
              showCopy
            />
          )}
          {left.length > 0 && models.length > 0 && !choosingPrepare && (
            <CopyField
              id={`${fieldId}-add-copy`}
              label={t('instance-profile-models-copy-from')}
              hint={t('instance-profile-models-copy-hint')}
              choose={t('instance-profile-models-copy-choose')}
              options={copyOptions}
              value={from}
              error={fromError === '' ? undefined : fromError}
              hidden={source !== 'copy'}
              ariaDisabled={sending || undefined}
              onValue={(value) => {
                setFrom(value)
                setFromError('')
              }}
            />
          )}
          {/* The buttons stay last whatever the choice shows (brief 81
              1.1), the create forms' place for them. Every branch but the
              prepare card ends with a row: the select branch's Add and
              Cancel, the others' Cancel alone, which does what Escape does
              (112 SA112.1). */}
          {!choosingPrepare && (
            <div className="save-actions">
              {/* The branch's own button, before Cancel (113 RA113.6). */}
              <NamesFailed unread={left.length === 0 && unnamedLeft} />
              {pool !== null && 'failed' in pool && pool.signIn && (
                <button
                  type="button"
                  id={`${fieldId}-add-sign-in`}
                  className="secondary"
                  onClick={() => signIn.ask(`${fieldId}-add-sign-in`)}
                >
                  {t('session-sign-in')}
                </button>
              )}
              {left.length > 0 && (
                <button
                  type="button"
                  id={`${fieldId}-add-button`}
                  className="primary"
                  aria-disabled={writing ? 'true' : undefined}
                  onClick={() => void add()}
                >
                  {t('instance-profile-models-add-button')}
                </button>
              )}
              <button
                type="button"
                className="secondary"
                aria-disabled={sending ? 'true' : undefined}
                onClick={closeAdd}
              >
                {t('confirm-cancel')}
              </button>
            </div>
          )}
        </form>
      )}
      {/* The section's one status line, and its alert, with the Sign in the
          session's end asks for after it. */}
      <p role="status" className="save-status">
        {status}
      </p>
      <NotConvergedRows rows={unfit} nameOf={nameOf} />
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.signIn && (
        <button
          type="button"
          id={`${fieldId}-models-sign-in`}
          className="secondary"
          onClick={() => signIn.ask(`${fieldId}-models-sign-in`)}
        >
          {t('session-sign-in')}
        </button>
      )}
      <RestartOffer
        ids={offer.ids}
        sent={offer.sent}
        nameOf={nameOf}
        renewals={renewals}
        onChanged={onChanged}
        onSent={offer.sentOne}
        onSignIn={signIn.ask}
      />
      {signIn.asking && (
        <SignInDialog onSignedIn={signIn.signedIn} onClose={signIn.close} />
      )}
    </section>
  )
}
