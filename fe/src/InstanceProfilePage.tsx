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
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import {
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { NotConvergedRows } from './NotConverged.tsx'
import { ConfirmRow, RowDelete } from './RowDelete.tsx'
import {
  announceCopy,
  copyNameFor,
  DuplicateRow,
  Sentence,
} from './ModelDuplicate.tsx'
import { SignInDialog } from './SignIn.tsx'
import { LoadingText } from './Skeleton.tsx'
import { CopyField, StartFromRadios, type Source } from './StartFrom.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'
import { reasonWords, rowsOf, type NotConvergedRow } from './unfit.ts'

/** One model entry of the profile: its id, how many placement keys it has
 *  (26.7's Placement column), and their values when the reply gives them (86.1). */
type Entry = { id: string; keys: number; values?: Record<string, string> }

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
type Pool = { ids: string[] } | { failed: string; signIn: boolean }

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
const FAILED: Refusal = {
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
  { words: (args: string[]) => string; field: string; reread?: boolean }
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
        : reply.status === 422 && key !== ''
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
          reply.body.field === named.field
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
    const gone = sessionRefusal(reply)
    if (gone !== null) return { ok: false, ...gone }
    // The three writes carry no revision (section 3, the coordinator's ruling
    // after api-contract.md IP4), so no answer here is a `stale-revision`: the
    // refusals that say the page is behind are the keyed ones of `keys`.
    if (!reply.ok) return { ok: false, ...refusalOf(profile, reply, keys) }
    return {
      ok: true,
      running: runningIds(reply.body),
      unfit: rowsOf(reply.body),
    }
  } catch {
    return { ok: false, ...FAILED }
  }
}

/** A POST of the Duplicate's two writes (85.8 to 85.10): the session's answers and
 *  the add's refusal mapping (`refusalOf`), and `unknown` for the answers that
 *  leave the outcome open (a 503 or 504, or a create answered with no id). */
type Posted =
  { ok: true; body: unknown } | ({ ok: false; unknown: boolean } & Refusal)

async function post(
  path: string,
  body: Record<string, string>,
  profile: string,
  keys: RefusalKeys,
  needId: boolean,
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
  if (reply.status === 503 || reply.status === 504)
    return { ok: false, unknown: true, ...FAILED }
  if (!reply.ok)
    return { ok: false, unknown: false, ...refusalOf(profile, reply, keys) }
  const made = isRecord(reply.body) ? reply.body.id : undefined
  if (needId && (typeof made !== 'string' || made === ''))
    return { ok: false, unknown: true, ...FAILED }
  return { ok: true, body: reply.body }
}

/** The path of one profile, and of its three model routes (IP4). */
const profilePath = (profile: string) =>
  `/api/profiles/instance/${encodeURIComponent(profile)}`
const modelsPath = (profile: string) => `${profilePath(profile)}/models`
const modelPath = (profile: string, model: string) =>
  `${modelsPath(profile)}/${encodeURIComponent(model)}`

/** The count of an entry's placement keys: a reply that names none has none. */
function count(value: unknown): number {
  return typeof value === 'number' && value > 0 ? Math.trunc(value) : 0
}

/** The keys the Placement cell shows by name (86.6); the others are counted. */
const PLACED_KEYS = ['ctx-size', 'device', 'tensor-split']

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
function placementCell(entry: Entry): ReactNode {
  if (entry.keys === 0) {
    return (
      <span className="muted">{t('instance-profile-placement-default')}</span>
    )
  }
  const values = entry.values
  const ctx = values?.['ctx-size']?.trim() ?? ''
  const devices = (values?.device ?? '')
    .split(',')
    .map((id) => id.trim())
    .filter((id) => id !== '')
  if (!values || (ctx === '' && devices.length === 0)) {
    return entry.keys === 1
      ? t('instance-profile-placement-count-one')
      : t('instance-profile-placement-count', String(entry.keys))
  }
  const others = Object.keys(values).filter(
    (key) => !PLACED_KEYS.includes(key),
  ).length
  const parts = [
    ...(ctx === '' ? [] : [t('instance-profile-placement-ctx', ctx)]),
    ...(devices.length === 0 ? [] : [devices.join(', ')]),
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
                  keys: count(entry.keys),
                  values: valuesOf(entry.values),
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
    }
  } catch {
    return { failed: t('instance-profile-models-load-failed'), signIn: false }
  }
}

/** One row of the copy sources the add's picker lists (brief 81 1.2): the id
 *  the add posts, the row's own name when the pool gives one (28 V2a.5), and
 *  the entry ids in the file's order. */
type SourceRow = { id: string; name?: string; models: string[] }

/** The instance profile pool the add's copy picker reads, one read at each
 *  opening of the form. A failed, malformed or session answer gives null: the
 *  form keeps the plain add and shows nothing (brief 81 1.2). */
async function readSourceRows(): Promise<SourceRow[] | null> {
  try {
    const reply = await call('/api/profiles/instance')
    if (!reply.ok || !isRecord(reply.body) || !Array.isArray(reply.body.rows))
      return null
    return reply.body.rows.flatMap((row) =>
      isRecord(row) && typeof row.id === 'string' && row.id !== ''
        ? [
            {
              id: row.id,
              name: typeof row.name === 'string' ? row.name : undefined,
              models: Array.isArray(row.models)
                ? row.models.filter(
                    (id): id is string => typeof id === 'string',
                  )
                : [],
            },
          ]
        : [],
    )
  } catch {
    return null
  }
}

/** The DOM id prefix of one entry's row: after an add or a remove the focus
 *  moves to a row's link, and a row's − keeps its own (26.8). */
const rowId = (model: string) => `model-${encodeURIComponent(model)}`

/** The DOM id of the add: the focus lands on it when the last row goes (26.8). */
const ADD_ID = 'instance-profile-models-add'

/** A reference's name for a text (28 V2a.3, V2a.4): nothing while the first
 *  names read is awaited, else the name, or name-unread when the read gave none. */
function refName(names: NamesView, pool: NamePool, id: string): string {
  if (names.names === null) return ''
  return names.nameOf(pool, id) ?? t('name-unread')
}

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
  }, [renewals])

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
  const refUnread =
    typeof answer === 'object' &&
    names.names !== null &&
    ((answer.server !== '' && names.nameOf('server', answer.server) === null) ||
      answer.models.some((m) => names.nameOf('model', m.id) === null))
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
      {/* A failed Read again says its failure alone, in the status (28 V2b.2). */}
      <p role="status">
        {readFailed
          ? t('instance-profiles-failed')
          : statusWithNames('', namesUnread, names.reading)}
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
            namesAbove={namesUnread}
            nameOf={nameOf}
            renewals={renewals}
            onRenewed={onRenewed}
            onKept={() => setRenewed((n) => n + 1)}
            onChanged={reread}
          />
          <ModelSection
            profile={id}
            namesAbove={namesUnread}
            models={answer.models}
            pool={pool}
            nameOf={nameOf}
            renewals={renewals}
            onRenewed={onRenewed}
            onKept={() => setRenewed((n) => n + 1)}
            onChanged={reread}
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

/** The section of 26.6: the server profile the instance profile runs, as a link
 *  to that profile, and the switch to every other profile of the pool. The
 *  select alone sends nothing: the button writes the choice. A refusal that
 *  names the field marks the select, says its words under it and takes the
 *  focus there; every other one goes to the section's alert, with a Sign in
 *  when the session ended. A 200 that names running instances leaves the
 *  restart offer (26.12). */
function ServerSection({
  profile,
  server,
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
  // The server profile the section shows it runs. It starts as the file says
  // and a switch sets it to the profile chosen: the write is the section's own
  // knowledge, and the read that follows it shows the same.
  const [runs, setRuns] = useState(server)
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
      }
    })
    return () => {
      live = false
    }
  }, [renewals])

  // A profile with no name is not offered (28 V2b.3).
  const free = (rows ?? []).filter(
    (row) => row.id !== runs && names.nameOf('server', row.id) !== null,
  )
  // A profile with no name is not offered: when the rest are unnamed too, the
  // names-failed words say why (28 V2b.3).
  const unnamedLeft =
    names.names !== null &&
    (rows ?? []).some(
      (row) => row.id !== runs && names.nameOf('server', row.id) === null,
    )
  const pickerUnread = unnamedLeft && !namesAbove
  const canSwitch = !busy && chosen !== ''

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
      setRuns(chosenId)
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

  return (
    <section>
      <h2>{t('instance-profile-server-title')}</h2>
      {/* The profile it runs, as a link to that profile (26.6). */}
      {runs === '' ? (
        <p>{t('instance-server-none')}</p>
      ) : (
        <p>
          <a href={serverProfileHref(runs)}>{refName(names, 'server', runs)}</a>
        </p>
      )}
      {/* Always mounted, so its effect moves the focus once the names are read
          (28 V2b.1), and its words land in a live region (round 4 F6). */}
      <NamesFailed unread={free.length === 0 && pickerUnread} />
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
      ) : rows === null || free.length === 0 ? null : (
        <div className="field">
          <div className="field-label">
            <label htmlFor={`${fieldId}-control`}>
              {t('instance-profile-server-switch-label')}
            </label>
          </div>
          <div className="field-control">
            <select
              id={`${fieldId}-control`}
              value={chosen}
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
              <option value="">{t('instance-profile-server-choose')}</option>
              {free.map((row) => (
                // R8 (26.6): the id alone. The port belongs to an instance
                // since IP6, and this profile has none: naming one here would
                // name a port the profile does not have.
                <option key={row.id} value={row.id}>
                  {names.nameOf('server', row.id)}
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
          </div>
          <Hint
            id={`${fieldId}-hint`}
            text={t('instance-profile-server-switch-hint')}
            open
          />
          {error !== '' && (
            <FieldError id={`${fieldId}-error`} text={error} alert />
          )}
        </div>
      )}
      {/* The section's one status line, and its alert, with the Sign in the
          session's end asks for after it (26.6). */}
      <p role="status" className="save-status">
        {statusWithNames(
          status,
          free.length === 0 && pickerUnread,
          names.reading,
        )}
      </p>
      <NotConvergedRows rows={unfit} nameOf={nameOf} />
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
  namesAbove,
  nameOf,
  renewals,
  onRenewed,
  onKept,
  onChanged,
}: {
  profile: string
  models: Entry[]
  /** The model profiles of the node, null while the read is awaited. */
  pool: Pool | null
  /** The page's names-failed line and its Read again are up: the add says none. */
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
  // The add: open, the model chosen, the words under the select, the add in
  // flight.
  const [adding, setAdding] = useState(false)
  const [chosen, setChosen] = useState('')
  const [error, setError] = useState('')
  const [sending, setSending] = useState(false)
  // The add's Start from (81): the choice, the pool rows the copy picker lists
  // (null while its read is awaited, failed or malformed), the chosen pair and
  // the words under the copy select; and the read's number, so an answer that
  // comes back for a closed or superseded opening is dropped.
  const [source, setSource] = useState<Source>('first')
  const [sourceRows, setSourceRows] = useState<SourceRow[] | null>(null)
  const [from, setFrom] = useState('')
  const [fromError, setFromError] = useState('')
  const sourceReads = useRef(0)
  // The add in flight, read by the press. A ref, set before the write is sent:
  // the state lands on the next render, so two presses in one go would each see
  // `sending` false and send the same model twice (the review's fourth
  // finding, as the switch has it for its button, 26.6).
  const inFlight = useRef(false)
  // The remove: the row asked about, the delete in flight, and the refusal the
  // confirm answers with (22 D4.7).
  const [removing, setRemoving] = useState<string | null>(null)
  const [deleting, setDeleting] = useState(false)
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
  // The Duplicate (85.6 to 85.10): the row whose form is open, the words under
  // the name and in the form, the status line the copy writes, the copy in
  // flight (a ref, read by a press before the state lands), and the section's
  // alert for a copy the add did not list.
  const [copyOf, setCopyOf] = useState<string | null>(null)
  const [copyError, setCopyError] = useState('')
  const [copyAlert, setCopyAlert] = useState<{
    content: ReactNode
    signIn: boolean
  } | null>(null)
  const [copyStatus, setCopyStatus] = useState('')
  const [copying, setCopying] = useState(false)
  const copyInFlight = useRef(false)
  // False once the section has gone: a copy in flight then still sends its add
  // (no rollback), but nothing after it moves the page or announces the copy.
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  const [unlisted, setUnlisted] = useState<{
    copy: string
    made: string
    reason: string
    signIn: boolean
    row: string
  } | null>(null)

  const listed = models.map((entry) => entry.id)
  // The add lists the node's model profiles (83: the listed ones included,
  // 84: their options carry the "(listed)" suffix), in the pool's order; a
  // profile with no name is not offered (28 V2b.3).
  const left =
    pool !== null && 'ids' in pool
      ? pool.ids.filter((id) => names.nameOf('model', id) !== null)
      : []
  // The add says names-failed when the unlisted ones are unnamed (28 V2b.3).
  const unnamedLeft =
    pool !== null &&
    'ids' in pool &&
    names.names !== null &&
    pool.ids.some(
      (id) => !listed.includes(id) && names.nameOf('model', id) === null,
    )
  const pickerUnread = unnamedLeft && !namesAbove
  const nameOfModel = (id: string) => refName(names, 'model', id)

  // The copy sources (81, brief 81 1.2): every (row, model) in the pool's order
  // then the file's; a pair missing either name is not offered (28 V2b.3), and
  // the option's text is the pair's two names, the separator this UI's pairs
  // use. The form keeps both ids and both names with the choice (81.3).
  const pairs = (sourceRows ?? []).flatMap((row) => {
    const profile = row.name ?? names.nameOf('instance', row.id)
    if (profile === null) return []
    return row.models.flatMap((model) => {
      const modelName = names.nameOf('model', model)
      return modelName === null
        ? []
        : [{ profileId: row.id, profile, modelId: model, modelName }]
    })
  })
  const pairOptions = pairs.map((pair, at) => ({
    id: String(at),
    name: `${pair.profile} · ${pair.modelName}`,
  }))

  /** The add's choice back to rest: the defaults radio, no pair, no words. */
  function resetAdd() {
    setChosen('')
    setError('')
    setSource('first')
    setFrom('')
    setFromError('')
    setSourceRows(null)
  }

  /** The `+`: the form opens with its choice at rest, and one read of the copy
   *  sources goes at the opening (brief 81 1.2); its answer lands only while
   *  this opening stands. */
  function openAdd() {
    const read = ++sourceReads.current
    setAdding(true)
    resetAdd()
    readSourceRows().then((rows) => {
      if (sourceReads.current === read) setSourceRows(rows)
    })
  }

  /** The add's Cancel, and Escape: the form goes with its choice and its
   *  check's words (81.8). */
  function closeAdd() {
    if (sending) return
    sourceReads.current += 1
    resetAdd()
    setAdding(false)
  }

  /** The add: the model chosen goes to the record, with the pair's ids when the
   *  copy radio is checked (81.5), the form closes, and the focus lands on the
   *  row the read gives back (26.8). */
  const add = async () => {
    if (inFlight.current) return
    if (chosen === '') {
      // A page check: the select is marked, described by the words, and takes
      // the focus once they are rendered; nothing is sent.
      flushSync(() => setError(t('field-error-choose')))
      document.getElementById(`${fieldId}-add-control`)?.focus()
      return
    }
    // The pair only when the copy radio is checked: a kept pair behind the
    // defaults radio posts nothing (brief 81 1.4).
    const pair =
      source === 'copy' && from !== '' ? (pairs[Number(from)] ?? null) : null
    if (source === 'copy' && pair === null) {
      // The same check under the copy select (81.5); with the model unchosen
      // too, the model check above won (DOM order).
      flushSync(() => setFromError(t('field-error-choose')))
      document.getElementById(`${fieldId}-add-copy`)?.focus()
      return
    }
    const model = chosen
    inFlight.current = true
    setSending(true)
    setAlert(null)
    setStatus('')
    offer.answer([])
    setUnfit([])
    const result = await write(
      modelsPath(profile),
      'POST',
      pair === null
        ? { model }
        : { model, fromProfile: pair.profileId, fromModel: pair.modelId },
      profile,
      {
        'no-model-profile-named': {
          words: (args) => t('api-no-model-profile-named', ...args),
          field: 'model',
        },
        'instance-profile-model-listed': {
          // 84 (brief 84.1): {0} is the model the form sent, by the names
          // store's name, the raw id when it lacks it; never the reply's args,
          // which are [<profile id>, <model id>], so args[0] is the page's own
          // profile (the precedent is no-instance-profile-model below).
          words: () =>
            t(
              'api-instance-profile-model-listed',
              names.nameOf('model', model) ?? model,
            ),
          field: '',
          // The review: the 409 says the entry is on the manager after all,
          // so the read shows the file.
          reread: true,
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
        // `no-instance-profile-model`'s {0} is the selected pair's model NAME
        // from the kept pair, never the reply's args (the manager answers the
        // pair's ids there).
        'no-instance-profile-named': {
          words: () => t('api-no-instance-profile-named'),
          field: 'from',
        },
        'no-instance-profile-model': {
          words: () =>
            t('api-no-instance-profile-model', pair?.modelName ?? ''),
          field: 'from',
        },
      },
    )
    if (result.ok) {
      resetAdd()
      setAdding(false)
      setStatus(
        pair === null
          ? t('instance-profile-model-added', nameOfModel(model))
          : t(
              'instance-profile-model-added-copied',
              nameOfModel(model),
              `${pair.profile} · ${pair.modelName}`,
            ),
      )
      offer.answer(result.running)
      setUnfit(result.unfit)
      const kept = await onChanged()
      if (kept) {
        // The read is in and rendered: the focus goes to the link of the row it
        // added (26.8).
        document.getElementById(`${rowId(model)}-link`)?.focus()
      } else {
        // The write worked and the read did not: the page keeps the rows it
        // shows and this section says its read failed (section 3, the review).
        setAlert({ text: t('request-failed'), signIn: false })
      }
    } else {
      if (result.field === 'model') {
        // The refusal names the select: it is marked, described, and takes the
        // focus; the form stays with its choice.
        flushSync(() => setError(result.text))
        document.getElementById(`${fieldId}-add-control`)?.focus()
      } else if (result.field === 'from') {
        // 81 (brief 81 1.4): the refusal names the copy source: its words go
        // under the copy select, which is marked and takes the focus; the radio
        // stays on copy and the pair is kept.
        flushSync(() => setFromError(result.text))
        document.getElementById(`${fieldId}-add-copy`)?.focus()
      } else {
        setAlert({ text: result.text, signIn: result.signIn })
      }
      // Section 3: the 409 that says the entry is on the manager leaves the
      // record read again. The refusal's words stay: they name the model the
      // form sent, resolved by the page (brief 84, the mapping above).
      if (result.reread && !(await onChanged()))
        setAlert((now) => now ?? { text: t('request-failed'), signIn: false })
    }
    inFlight.current = false
    setSending(false)
  }

  /** The remove of `model`: the row leaves with the read, and the focus goes to
   *  the next row's link, the add when it was the last (26.8). */
  const remove = async (model: string) => {
    if (deleting) return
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
      setStatus(t('instance-profile-model-removed', nameOfModel(model)))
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
    setDeleting(false)
  }

  /** The minus: the confirm opens in place after the row. The line above the
   *  table is this remove's too, so an older refusal's words go (22 D4
   *  review D4). */
  function openRemove(model: string) {
    if (deleting) return
    setRemoving(model)
    setConfirmAlert(null)
    setStatus('')
    setAlert(null)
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

  /** The Duplicate of a row: its form opens after the row, the row's remove
   *  confirm goes, and the name is offered (85.7). */
  function openCopy(model: string) {
    if (copying || copyOf === model) return
    flushSync(() => {
      setRemoving(null)
      setConfirmAlert(null)
      setUnlisted(null)
      setCopyError('')
      setCopyAlert(null)
      setCopyStatus('')
      setCopyOf(model)
    })
  }

  /** Cancel, or Escape: the form goes and the focus returns to the row's
   *  Duplicate (85.7). Nothing goes while a copy runs. */
  function closeCopy() {
    if (copyInFlight.current || copyOf === null) return
    const row = copyOf
    flushSync(() => {
      setCopyOf(null)
      setCopyError('')
      setCopyAlert(null)
      setCopyStatus('')
    })
    document.getElementById(`${rowId(row)}-duplicate`)?.focus()
  }

  /** The Duplicate's send (85.8 to 85.10): the copy by name from the source, then
   *  the add of the copy with the source's pair. A refused create leaves the form
   *  open with the name kept; a refused add leaves the copy made and unlisted,
   *  with a link to it, and nothing is rolled back. */
  const copy = async (source: string, typed: string) => {
    if (copyInFlight.current) return
    const name = typed.trim()
    if (name === '') {
      flushSync(() => setCopyError(t('field-error-required')))
      document.getElementById(`${rowId(source)}-copy-name`)?.focus()
      return
    }
    const sourceName = nameOfModel(source)
    copyInFlight.current = true
    flushSync(() => {
      setCopying(true)
      setCopyError('')
      setCopyAlert(null)
      setCopyStatus(t('instance-profile-duplicating'))
      setUnlisted(null)
    })
    const done = () => {
      copyInFlight.current = false
      setCopying(false)
      setCopyStatus('')
    }
    const first = await post(
      '/api/profiles/model',
      { name, from: source },
      profile,
      {
        'model-profile-name-taken': {
          words: (args) => t('api-model-profile-name-taken', ...args),
          field: 'name',
        },
        'invalid-model-profile-id': {
          words: (args) => t('api-invalid-model-profile-id', ...args),
          field: 'name',
        },
        // The source was deleted elsewhere: the words go under the form, and the
        // page reads again.
        'no-model-profile-named': {
          words: () => t('api-no-model-profile-named'),
          field: 'from',
          reread: true,
        },
      },
      true,
    )
    if (!first.ok) {
      if (first.unknown) {
        // The copy may or may not exist: the words say so and point to the list.
        setCopyAlert({
          content: (
            <Sentence
              text={t('instance-profile-duplicate-unknown')}
              nodes={[
                <a key="list" href="#/profiles/model">
                  {t('nav-model-profiles')}
                </a>,
              ]}
            />
          ),
          signIn: false,
        })
      } else if (first.field === 'name') {
        // The name is refused: the field is marked, and takes the focus.
        flushSync(() => setCopyError(first.text))
        document.getElementById(`${rowId(source)}-copy-name`)?.focus()
      } else {
        setCopyAlert({ content: first.text, signIn: first.signIn })
      }
      if (first.reread) await onChanged()
      done()
      return
    }
    const made =
      isRecord(first.body) && typeof first.body.id === 'string'
        ? first.body.id
        : ''
    const second = await post(
      modelsPath(profile),
      { model: made, fromProfile: profile, fromModel: source },
      profile,
      {
        'no-instance-profile-named': {
          words: () => t('api-no-instance-profile-named'),
          field: '',
        },
        'no-instance-profile-model': {
          words: () => t('api-no-instance-profile-model', sourceName),
          field: '',
        },
        'no-model-profile-named': {
          words: () => t('instance-profile-duplicate-gone'),
          field: '',
        },
        'instance-profile-model-listed': {
          words: () => t('api-instance-profile-model-listed', name),
          field: '',
          reread: true,
        },
      },
      false,
    )
    if (!second.ok) {
      // The copy exists and is not listed here: the form closes, the section says
      // so with a link to the copy, and the focus goes to that link.
      const reason = second.unknown
        ? t('instance-profile-duplicate-add-unknown')
        : second.text
      flushSync(() => {
        setCopyOf(null)
        setCopyError('')
        setCopyAlert(null)
        setUnlisted({
          copy: name,
          made,
          reason,
          signIn: second.signIn,
          row: source,
        })
      })
      document.getElementById(`${fieldId}-copy-link`)?.focus()
      void names.read()
      await onChanged()
      done()
      return
    }
    // The names are read before the page moves; a failed read still goes on.
    await names.read().catch(() => false)
    if (!mounted.current) {
      done()
      return
    }
    const hash = instanceProfileModelHref(profile, made)
    announceCopy(hash, name, sourceName, source)
    window.location.hash = hash
    done()
  }

  const showTable = models.length > 0
  // The copy the add did not list (85.10, 86.13, 86.15): one notice, in the
  // source's row while that row is listed, else after the table. Never both.
  const unlistedNotice = (copied: NonNullable<typeof unlisted>) => (
    <>
      <p role="alert" className="notice">
        <Icon name="triangle-alert" />
        <span>
          <Sentence
            text={t('instance-profile-duplicate-unlisted')}
            nodes={[
              <a
                key="copy"
                id={`${fieldId}-copy-link`}
                href={modelProfileHref(copied.made)}
              >
                {copied.copy}
              </a>,
              copied.reason,
            ]}
          />
        </span>
      </p>
      <p className="unlisted-actions">
        <a id={`${fieldId}-copy-list`} href="#/profiles/model">
          {t('instance-profile-duplicate-open-list')}
        </a>
      </p>
      {copied.signIn === true && (
        <button
          type="button"
          id={`${fieldId}-copy-sign-in`}
          className="secondary"
          onClick={() => signIn.ask(`${fieldId}-copy-sign-in`)}
        >
          {t('session-sign-in')}
        </button>
      )}
    </>
  )

  return (
    <section>
      <h2>{t('instance-profile-models-title')}</h2>
      <p className="intro">{t('instance-profile-models-intro')}</p>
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
                <th scope="col">
                  {t('instance-profile-models-column-placement')}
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
                  <tr>
                    <td>
                      <a
                        id={`${rowId(entry.id)}-link`}
                        href={instanceProfileModelHref(profile, entry.id)}
                      >
                        {nameOfModel(entry.id)}
                      </a>
                      {/* Brief 87.4: the same Placement text under the name, shown
                          below 480 px (index.css); its lead is the column's word. */}
                      <span className="placement-inline">
                        <span className="visually-hidden">
                          {`${t('instance-profile-models-column-placement')}: `}
                        </span>
                        {placementCell(entry)}
                      </span>
                    </td>
                    <td>{placementCell(entry)}</td>
                    <td>
                      <button
                        type="button"
                        id={`${rowId(entry.id)}-duplicate`}
                        className="ot-add ot-duplicate"
                        aria-expanded={copyOf === entry.id}
                        aria-disabled={copying || undefined}
                        onClick={() => {
                          if (copyOf === entry.id)
                            document
                              .getElementById(`${rowId(entry.id)}-copy-name`)
                              ?.focus()
                          else openCopy(entry.id)
                        }}
                      >
                        <Icon name="copy" />
                        <span className="visually-hidden">
                          {t(
                            'instance-profile-duplicate-title',
                            nameOfModel(entry.id),
                          )}
                        </span>
                      </button>
                      <RowDelete
                        domId={`${rowId(entry.id)}-minus`}
                        name={t(
                          'instance-profile-models-remove-row',
                          nameOfModel(entry.id),
                        )}
                        // A model profile an instance runs is removable here
                        // (26.8): only this profile's entry goes.
                        reason={null}
                        disabled={false}
                        busy={deleting || copying}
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
                      columns={3}
                      question={t(
                        'instance-profile-models-remove-question',
                        nameOfModel(entry.id),
                      )}
                      verb={t('instance-profile-models-remove')}
                      // R10: the row removes an entry, the model profile
                      // stays, so the running line says a remove, not a delete.
                      status={
                        deleting ? t('instance-profile-model-removing') : ''
                      }
                      alert={confirmAlert}
                      running={deleting}
                      onConfirm={() => void remove(entry.id)}
                      onCancel={() => closeRemove(entry.id)}
                      onSignIn={() => signIn.ask('session-sign-in')}
                    />
                  )}
                  {copyOf === entry.id && (
                    // The form in place, after its row (85.7): the name it
                    // offers is the one no model profile name holds.
                    <DuplicateRow
                      rowDomId={rowId(entry.id)}
                      sourceName={nameOfModel(entry.id)}
                      prefill={copyNameFor(
                        nameOfModel(entry.id),
                        names.names === null
                          ? []
                          : Object.values(names.names.model),
                      )}
                      busy={copying}
                      status={copyStatus}
                      error={copyError}
                      alert={copyAlert}
                      onCopy={(typed) => void copy(entry.id, typed)}
                      onCancel={closeCopy}
                      onSignIn={() =>
                        signIn.ask(`${rowId(entry.id)}-duplicate`)
                      }
                    />
                  )}
                  {unlisted !== null && unlisted.row === entry.id && (
                    // The copy the add did not list (85.10, 86.13): a row after
                    // its source's, its link the focus's place.
                    <tr>
                      <td colSpan={3} className="unlisted-cell">
                        {unlistedNotice(unlisted)}
                      </td>
                    </tr>
                  )}
                </Fragment>
              ))}
            </tbody>
          </table>
        </div>
      )}
      {unlisted !== null && !listed.includes(unlisted.row) && (
        <>{unlistedNotice(unlisted)}</>
      )}
      {/* The add, after the table's place (26.8): the button opens the form;
          Cancel and Escape close it, and a press while the form is open leaves
          it as it is (81.8). */}
      <button
        type="button"
        id={ADD_ID}
        className="ot-add"
        aria-expanded={adding}
        aria-disabled={copying || undefined}
        onClick={() => {
          if (!adding && !copying) openAdd()
        }}
      >
        <Icon name="plus" />
        <span className="visually-hidden">
          {t('instance-profile-models-add')}
        </span>
      </button>
      {adding && (
        <form
          aria-labelledby={`${fieldId}-add-title`}
          onSubmit={(e) => {
            e.preventDefault()
            void add()
          }}
          onKeyDown={(e) => {
            // Escape closes the form, as Cancel does; not while the add runs.
            if (e.key === 'Escape' && !sending) closeAdd()
          }}
        >
          <h3 id={`${fieldId}-add-title`}>
            {t('instance-profile-models-add-title')}
          </h3>
          {/* Always mounted, so its effect moves the focus once the names are read
              (28 V2b.1). */}
          <p role="status">
            {statusWithNames('', left.length === 0 && pickerUnread)}
          </p>
          <NamesFailed unread={left.length === 0 && pickerUnread} />
          {pool === null ? (
            <LoadingText text={t('instance-models-loading')} />
          ) : 'failed' in pool ? (
            <>
              <p>{pool.failed}</p>
              {pool.signIn && (
                <button
                  type="button"
                  id={`${fieldId}-add-sign-in`}
                  className="secondary"
                  onClick={() => signIn.ask(`${fieldId}-add-sign-in`)}
                >
                  {t('session-sign-in')}
                </button>
              )}
            </>
          ) : left.length === 0 ? (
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
                  aria-disabled={sending || undefined}
                  aria-invalid={error === '' ? undefined : true}
                  aria-describedby={
                    error === '' ? undefined : `${fieldId}-add-error`
                  }
                  onChange={(e) => {
                    setChosen(e.target.value)
                    setError('')
                  }}
                >
                  <option value="">
                    {t('instance-profile-models-add-choose')}
                  </option>
                  {left.map((id) => (
                    <option key={id} value={id}>
                      {listed.includes(id)
                        ? `${nameOfModel(id)} ${t('instance-profile-models-add-listed')}`
                        : nameOfModel(id)}
                    </option>
                  ))}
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
          {/* The Start from choice and the copy picker (81): with a named
              pair the fieldset offers the two sources and CopyField the
              pairs, mounted behind `hidden` while the defaults is checked
              so the pair survives a switch; with none, the form is what it
              is today. Only the select branch has a choice to make. */}
          {left.length > 0 && pairs.length > 0 && (
            <StartFromRadios
              id={`${fieldId}-add-source`}
              source={source}
              onSource={setSource}
              firstLabel={t('instance-profile-models-source-defaults')}
              copyLabel={t('instance-profile-models-source-copy')}
              showCopy
            />
          )}
          {left.length > 0 && pairs.length > 0 && (
            <CopyField
              id={`${fieldId}-add-copy`}
              label={t('instance-profile-models-copy-from')}
              hint={t('instance-profile-models-copy-hint')}
              choose={t('instance-profile-models-copy-choose')}
              options={pairOptions}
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
              1.1), the create forms' place for them; the add-none state shows
              no row: there the form has no action to take, every named action
              is a link (the designer's ruling (a), 82.3). */}
          {left.length > 0 && (
            <div className="save-actions">
              <button
                type="button"
                id={`${fieldId}-add-button`}
                className="primary"
                aria-disabled={sending ? 'true' : undefined}
                onClick={() => void add()}
              >
                {t('instance-profile-models-add-button')}
              </button>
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
