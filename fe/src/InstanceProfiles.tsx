// The Instance profiles page (#/profiles/instance, signed in): the pool read
// once each time the page opens from GET /api/profiles/instance, one row per
// profile in the reply's order, the id a link to its page, its server profile
// a link to that page, the model count, and the instances that run it (brief
// 26, 26.2). The columns do not sort, as the server list's do not. Below 480 px
// the Server profile column folds into the name cell as a muted second line,
// the way 22 D4.35 folds the Engine. The row's trash can is the shared one
// (26.3, 22 D4), and the list's + at the end of the list discloses the create
// form of 26.4, whose shape is the server list's create of 17b.
import {
  Fragment,
  useCallback,
  useEffect,
  useId,
  useRef,
  useState,
} from 'react'
import { flushSync } from 'react-dom'
import {
  apiError,
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { Check, FieldError, Hint, HintToggle } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { engineLabel, LLAMA, useEngines } from './engines.ts'
import { type NameOf } from './Instances.tsx'
import { useNames } from './names.ts'
import { NamesFailed, statusWithNames } from './NamesFailed.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { isNameRefusal, refusalOf, type RefusalTable } from './refusal.ts'
import {
  CopyField,
  copyOptions,
  StartFromRadios,
  type Source,
} from './StartFrom.tsx'
import {
  ConfirmRow,
  DeleteReasons,
  RowDelete,
  useRowDelete,
} from './RowDelete.tsx'
import {
  instanceHref,
  instanceProfileHref,
  serverProfileHref,
} from './route.ts'
import SignIn from './SignIn.tsx'
import type { Session, SignedOut } from './session.ts'
import { Lines, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'
import { revealForm } from './revealForm.ts'

/** One row of the pool, as the page reads it. */
type InstanceProfile = {
  id: string
  /** The row's own name, when the pool gives one (28 V2a.5); the store's otherwise. */
  name?: string
  /** The server profile it runs. */
  server: string
  /** The engine of the server profile it runs (98.B3; llama.cpp when unnamed). */
  engine: string
  /** False when the engine is no longer installed (98.10). */
  engineAvailable: boolean
  /** The model profiles it serves. */
  models: string[]
  /** The entries (Shadows) the profile holds; absent on an older bff (brief 89.1). */
  shadowCount?: number
  /** The instances that run it. */
  usedBy: string[]
}

/** The row of a reply body, null when the item names nothing to open: an id
 *  that is not a non-empty string has no page (17a.4). */
function rowOf(value: unknown): InstanceProfile | null {
  if (typeof value !== 'object' || value === null) return null
  const item = value as Record<string, unknown>
  if (typeof item.id !== 'string' || item.id === '') return null
  const words = (value: unknown): string[] =>
    Array.isArray(value)
      ? value.filter((word): word is string => typeof word === 'string')
      : []
  // A count is a whole number of entries, never negative; anything else is
  // absent (the models' length stands in for it).
  const count = (value: unknown): number | undefined =>
    typeof value === 'number' && Number.isInteger(value) && value >= 0
      ? value
      : undefined
  return {
    id: item.id,
    name: typeof item.name === 'string' ? item.name : undefined,
    server: typeof item.server === 'string' ? item.server : '',
    engine: typeof item.engine === 'string' ? item.engine : LLAMA,
    engineAvailable: item.engineAvailable !== false,
    models: words(item.models),
    shadowCount: count(item.shadowCount),
    usedBy: words(item.usedBy),
  }
}

/** The Configurations column's words (brief 89.2): the count of the profile's
 *  entries, its singular, the none. The name cell's muted line repeats them
 *  (the IP6a review R2), so the cell and the line are one function and not two
 *  copies that can drift. */
function shadowWords(shadows: number): string {
  if (shadows === 0) return t('instance-profiles-models-none')
  if (shadows === 1) return t('instance-profiles-configurations-count-one')
  return t('instance-profiles-configurations-count', String(shadows))
}

/** What the read gave: the rows, the error of its message, or the session. */
type Answer =
  | InstanceProfile[]
  | { error: 'client-unavailable' | 'failed' }
  | 'signed-out'
  | 'revoked'

async function readInstancePool(): Promise<Answer> {
  try {
    const reply = await call('/api/profiles/instance')
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      return apiError(reply.body)?.key === 'client-unavailable'
        ? { error: 'client-unavailable' }
        : { error: 'failed' }
    }
    const body = reply.body
    if (!isRecord(body) || !Array.isArray(body.rows)) return { error: 'failed' }
    return body.rows
      .map(rowOf)
      .filter((row): row is InstanceProfile => row !== null)
  } catch {
    return { error: 'failed' }
  }
}

/** A server profile the create form's select lists: its id and its engine. */
type ServerChoice = { id: string; engine: string }

/** The server profiles the create form's select lists (26.4), empty
 *  when the read did not answer: the form says a server profile has to be
 *  created first, which is true of a pool the page cannot read. */
async function readServerChoices(): Promise<ServerChoice[]> {
  try {
    const reply = await call('/api/profiles/server')
    if (!reply.ok || !Array.isArray(reply.body)) return []
    return reply.body
      .filter(isRecord)
      .filter((item) => typeof item.id === 'string' && item.id !== '')
      .map((item) => ({
        id: String(item.id),
        engine: typeof item.engine === 'string' ? item.engine : LLAMA,
      }))
  } catch {
    return []
  }
}

export default function InstanceProfiles({
  onSignedOut,
  onRenewed,
  nameOf,
}: {
  /** The session a read says is gone. */
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the form's dialog: true when the page stays. */
  onRenewed: (session: Session) => boolean
  /** The name of an instance by its id: the Used by cell says the word the
   *  menu uses (16 17f.4). */
  nameOf: NameOf
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The names of the profiles (28 V2a.1): read again whenever the pool is.
  const readNames = useNames().read
  // The server profiles the create form chooses from, read with the list.
  const [servers, setServers] = useState<ServerChoice[]>([])

  // The arrival focus (fe/DESIGN.md 2.3, as 16 17a.1): the page gives its h1
  // the focus when it opens.
  useEffect(() => {
    document.getElementById('page-heading')?.focus()
  }, [])

  useEffect(() => {
    let live = true
    readInstancePool().then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
    readServerChoices().then((choices) => {
      if (live) setServers(choices)
    })
    return () => {
      live = false
    }
  }, [onSignedOut])

  /** The pool read again for the rows already on screen: a create the manager
   *  could not answer is answered by the list, and the form stays open (17b.5). */
  const reload = useCallback(() => {
    void readNames()
    readInstancePool().then((a) => {
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
  }, [onSignedOut, readNames])

  /** The pool read again by a row delete (22 D4.7): the same read, and the ids
   *  it brought, so the list knows whether the row is there. */
  const reread = useCallback(async (): Promise<string[] | null> => {
    const a = await readInstancePool()
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return null
    }
    setAnswer(a)
    return Array.isArray(a) ? a.map((p) => p.id) : null
  }, [onSignedOut])

  /** Read again, after a failed read (23 A9.2): the answer on screen, then the
   *  focus on the h1. */
  const readAgain = useCallback(async () => {
    const a = await readInstancePool()
    void readNames()
    if (a === 'signed-out' || a === 'revoked')
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
    else {
      flushSync(() => setAnswer(a))
      focusHeading()
    }
  }, [onSignedOut, readNames])

  return (
    <>
      <PageHeading text={t('instance-profiles-title')} />
      <section>
        <p className="intro">{t('instance-profiles-intro')}</p>
        <Body
          answer={answer}
          servers={servers}
          onRenewed={onRenewed}
          onReload={reload}
          onReread={reread}
          onReadAgain={readAgain}
          nameOf={nameOf}
        />
      </section>
    </>
  )
}

/** The list's own line, then the table with a trash can per row, then the
 *  opener of the create form after it, or the message in the table's place. The
 *  delete and its confirm row are 22 D4: the words land on the line above the
 *  table, and the pool is read again in place. */
function Body({
  answer,
  servers,
  onRenewed,
  onReload,
  onReread,
  onReadAgain,
  nameOf,
}: {
  answer: Answer | undefined
  /** The server profiles the create form lists. */
  servers: ServerChoice[]
  onRenewed: (session: Session) => boolean
  onReload: () => void
  onReread: () => Promise<string[] | null>
  onReadAgain: () => Promise<void>
  nameOf: NameOf
}) {
  const uid = useId()
  const engines = useEngines()
  // The list's own lines, above the table (22 D4.6).
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The sign-in the group's 401 asks for (22 D4.7): the dialog of the create form.
  const [asking, setAsking] = useState(false)
  // The rows a delete removed: a 204 takes the row out with no read (22 D4.6),
  // and the next read of the pool replaces the list.
  const [removed, setRemoved] = useState<string[]>([])
  const poolNames = useNames()
  /** A row's name by its id: its own, else the store's (28 V2a.5). */
  const nameFor = (id: string) =>
    (Array.isArray(answer)
      ? answer.find((p) => p.id === id)?.name
      : undefined) ?? poolNames.nameOf('instance', id)
  const rows = Array.isArray(answer)
    ? answer.filter((p) => !removed.includes(p.id))
    : []
  const del = useRowDelete({
    path: (id) => `/api/profiles/instance/${encodeURIComponent(id)}`,
    deleted: (id) =>
      t('instance-profiles-deleted', nameFor(id) ?? t('name-unread')),
    remove: (id) => setRemoved((ids) => [...ids, id]),
    reread: onReread,
    order: rows.map((p) => p.id),
    minus: (id) => document.getElementById(`${uid}-delete-${id}`),
    // The list's own control: the + of the create, after the table (22 D4.6).
    lastResort: () => document.getElementById('instance-profiles-new'),
    onStatus: setStatus,
    onAlert: setAlert,
    onSignIn: () => setAsking(true),
  })

  // The first names read is awaited with the rows (28 V2a.3).
  if (answer === undefined || poolNames.names === null) {
    // The rows' skeleton (17a.3): three lines in the table's place, the read's
    // words in the DOM and out of sight from the first frame. No opener: a
    // profile is made in a pool that is there (17b.1).
    return (
      <Loading text={t('instance-profiles-loading')} shape={<Lines n={3} />} />
    )
  }
  if (answer === 'signed-out' || answer === 'revoked') {
    return <LoadingText text={t('instance-profiles-loading')} />
  }
  if (!Array.isArray(answer)) {
    return (
      <>
        <p>
          {answer.error === 'client-unavailable'
            ? t('api-client-unavailable')
            : t('instance-profiles-failed')}
        </p>
        <ReadAgain onRead={onReadAgain} />
      </>
    )
  }
  /** The pool the read gave empty: the message in the table's place (17a.3). A
   *  pool emptied by the reader's own deletes keeps the table, whose rows the
   *  list is answering for (22 D4.6). */
  const empty = rows.length === 0 && removed.length === 0
  /** A name the read did not give (28 V2a.4): the row's own, or its server's. */
  const unread = rows.some(
    (p) =>
      (p.name ?? poolNames.nameOf('instance', p.id)) === null ||
      (p.server !== '' && poolNames.nameOf('server', p.server) === null),
  )

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById('session-sign-in')?.focus()
  }

  /** A sign-in in the dialog: the list keeps its rows, the words of the refusal
   *  go with the dialog, and the focus returns to the Sign in (22 D4.7). */
  function signedIn(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setAsking(false)
      if (kept) setAlert(null)
    })
    if (!kept) return
    document.getElementById('session-sign-in')?.focus()
  }

  return (
    <>
      <p role="status" className="save-status" aria-live="polite">
        {statusWithNames(status, unread, poolNames.reading)}
      </p>
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.signIn && (
        <button
          type="button"
          id="session-sign-in"
          className="secondary"
          onClick={() => setAsking(true)}
        >
          {t('session-sign-in')}
        </button>
      )}
      <NamesFailed unread={unread} />
      {empty ? (
        <p>{t('instance-profiles-empty')}</p>
      ) : (
        <div className="table-scroll">
          <table className="instance-profiles" aria-labelledby="page-heading">
            <thead>
              <tr>
                <th scope="col">{t('instance-profiles-column-name')}</th>
                <th scope="col">{t('instance-profiles-column-server')}</th>
                <th scope="col">{t('instance-profiles-column-models')}</th>
                <th scope="col">{t('instance-profiles-column-used-by')}</th>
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
              {rows.map((p) => {
                // The configuration count of the Configurations column (brief
                // 89.2), the words of `shadowWords` so the name cell's muted
                // line says the same words (IP6a review R2): a row read at 320
                // px, where both columns are folded, says what the row says at
                // 1280 px.
                const shadows = p.shadowCount ?? p.models.length
                const configurations =
                  shadows === 0 ? (
                    <span className="muted">
                      {t('instance-profiles-models-none')}
                    </span>
                  ) : (
                    shadowWords(shadows)
                  )
                // The server profile: the link to its page, in its own column
                // and in the name cell's second line (26.2, the way 22 D4.35
                // folds the Engine): the sheet hides the two columns below 480
                // px, where the line is what says what runs the profile. The
                // line's link takes the line's colour (the sheet's `.muted a`),
                // so a row shows one purple link, the row's (IP6a review R2).
                // The DOM always holds both copies.
                const name = p.name ?? poolNames.nameOf('instance', p.id)
                const serverName = poolNames.nameOf('server', p.server)
                const server =
                  p.server === '' ? null : (
                    <a href={serverProfileHref(p.server)}>
                      {serverName ?? t('name-unread')}
                    </a>
                  )
                const line =
                  server === null ? null : (
                    <span className="muted">
                      {server}{' '}
                      <span className="instance-profile-count">
                        {shadowWords(shadows)}
                      </span>
                    </span>
                  )

                return (
                  <Fragment key={p.id}>
                    <tr>
                      <td>
                        <a href={instanceProfileHref(p.id)}>
                          {name ?? t('name-unread')}
                        </a>
                        {engines.showEngine(p.engine) && (
                          <div className="engine-line">
                            {p.engineAvailable
                              ? engines.engineName(p.engine)
                              : t(
                                  'model-profiles-engine-not-available',
                                  engines.engineName(p.engine),
                                )}
                          </div>
                        )}
                        {line}
                      </td>
                      <td>{server}</td>
                      <td>{configurations}</td>
                      <td>
                        {p.usedBy.length === 0 ? (
                          <span className="muted">
                            {t('instance-profiles-unused')}
                          </span>
                        ) : (
                          // The name the menu uses, comma-separated (26.2). The
                          // cell is the name alone: a list of two instances
                          // sharing a name says it twice, and the row's own key
                          // is the profile. The id beside the name is the
                          // InstanceLink's rule (22 D4.37), kept for the
                          // sentence of a page that names one instance.
                          p.usedBy.map((id, n) => (
                            <Fragment key={id}>
                              {n > 0 && ', '}
                              <a href={instanceHref(id)}>{nameOf(id)}</a>
                            </Fragment>
                          ))
                        )}
                      </td>
                      {/* The row's actions (22 D4.23): the trash can alone, in
                          the column every row ends with. */}
                      <td>
                        <RowDelete
                          domId={`${uid}-delete-${p.id}`}
                          name={t(
                            'instance-profiles-delete-row',
                            name ?? t('name-unread'),
                          )}
                          reason={
                            name === null
                              ? t('names-failed')
                              : p.usedBy.length === 0
                                ? null
                                : t('instance-profiles-delete-in-use')
                          }
                          disabled={name === null || p.usedBy.length > 0}
                          busy={del.deleting}
                          open={del.confirming === p.id}
                          onPress={() => del.open(p.id)}
                        />
                      </td>
                    </tr>
                    {del.confirming === p.id && (
                      <ConfirmRow
                        columns={5}
                        question={t(
                          'instance-profiles-delete-question',
                          name ?? t('name-unread'),
                        )}
                        status={del.status}
                        alert={del.alert}
                        running={del.deleting}
                        onConfirm={del.confirm}
                        onCancel={del.close}
                        onSignIn={() => setAsking(true)}
                      />
                    )}
                  </Fragment>
                )
              })}
            </tbody>
          </table>
        </div>
      )}
      <Create
        rows={rows}
        servers={servers}
        onRenewed={onRenewed}
        onReload={onReload}
      />
      {/* The reasons the disabled trash can describes (22 D4.2): out of the
          cells, and after the list's own controls, so the line is all that
          stands above the table and the + keeps its place after the box. */}
      <DeleteReasons
        items={rows
          .filter(
            (p) =>
              (p.name ?? poolNames.nameOf('instance', p.id)) === null ||
              p.usedBy.length > 0,
          )
          .map((p) => ({
            id: `${uid}-delete-${p.id}`,
            // A name the read did not give wins over the use (28 V2a.4).
            reason:
              (p.name ?? poolNames.nameOf('instance', p.id)) === null
                ? t('names-failed')
                : t('instance-profiles-delete-in-use'),
          }))}
      />
      {asking && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={signedIn}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </>
  )
}

/** The create answers with the words of its own keys; each key is one literal
 *  t() call, as every page's table is (17b.5). The field a refusal marks is the
 *  one the reply names, so the table names none. */
const CREATE_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'invalid-instance-profile-id':
        return t('api-invalid-instance-profile-id', ...args)
      case 'profile-bad-name':
        return t('api-profile-bad-name', ...args)
      case 'profile-name-taken':
        return t('api-profile-name-taken', ...args)
      case 'comment-markers':
        return t('api-comment-markers', ...args)
      case 'instance-profile-name-taken':
        return t('api-instance-profile-name-taken', ...args)
      case 'no-instance-profile-named':
        return t('api-no-instance-profile-named', ...args)
      case 'no-server-profile-named':
        return t('api-no-server-profile-named', ...args)
      default:
        return undefined
    }
  },
  field: () => undefined,
}

/** The create form in place (26.4, fe/DESIGN.md 5.2, as 16 17b2.1): the opener
 *  discloses a form right after it. Everything the reader typed is the form's
 *  own, so closing it clears all of it. */
function Create({
  rows,
  servers,
  onRenewed,
  onReload,
}: {
  rows: InstanceProfile[]
  /** The server profiles to choose from. */
  servers: ServerChoice[]
  onRenewed: (session: Session) => boolean
  onReload: () => void
}) {
  const uid = useId()
  const nameId = `${uid}-name`
  const serverId = `${uid}-server`
  const opener = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  // A create is in flight: the form stays open with it (17b review R1).
  const sendingRef = useRef(false)

  /** Cancel, or the opener pressed again: the form goes, its fields, errors and
   *  alert with it, and the focus returns to the opener (17b.2). While a create
   *  runs nothing closes: the form, its status line and the request stay as they
   *  are, and the focus does not move (17b review R1). */
  function close() {
    if (sendingRef.current) return
    setOpen(false)
    opener.current?.focus()
  }

  return (
    <>
      <button
        ref={opener}
        type="button"
        id="instance-profiles-new"
        className="ot-add"
        aria-expanded={open}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <Icon name="plus" />
        <span className="visually-hidden">{t('instance-profiles-new')}</span>
      </button>
      {open && (
        <CreateForm
          nameId={nameId}
          serverId={serverId}
          rows={rows}
          servers={servers}
          sendingRef={sendingRef}
          onClose={close}
          onRenewed={onRenewed}
          onReload={onReload}
        />
      )}
    </>
  )
}

/** The form itself, mounted while it is open (26.4): its Name, its Server
 *  profile select, the two buttons, the status line and the alert place. */
function CreateForm({
  nameId,
  serverId,
  rows,
  servers,
  sendingRef,
  onClose,
  onRenewed,
  onReload,
}: {
  nameId: string
  serverId: string
  /** The pool's rows: the copy choice shows only when there is one (26.4). */
  rows: InstanceProfile[]
  /** The server profiles to choose from. */
  servers: ServerChoice[]
  /** Set while the POST runs, read by the close (17b review R1). */
  sendingRef: { current: boolean }
  onClose: () => void
  onRenewed: (session: Session) => boolean
  onReload: () => void
}) {
  const poolNames = useNames()
  const engines = useEngines()
  // The pool's names: a profile with no name is left out (28 V2b.3); each names
  // its engine where the engine rule shows it (98.6).
  const serverOptions = copyOptions(
    servers.map((s) => {
      const name = poolNames.nameOf('server', s.id)
      return {
        id: s.id,
        name: name === null ? null : engineLabel(engines, name, s.engine),
        engine: s.engine,
      }
    }),
  )
  const uid = useId()
  const titleId = `${uid}-title`
  const [name, setName] = useState('')
  const [server, setServer] = useState('')
  const [source, setSource] = useState<Source>('first')
  const [from, setFrom] = useState('')
  // The carry pick of the copy form (brief 82 section 8): the checked candidate
  // ids in the source's file order, `null` while every candidate is checked (an
  // untouched copy posts no `carry`); reset to all checked when the source
  // changes.
  const [carryPick, setCarryPick] = useState<string[] | null>(null)
  // The model list's `usedBy` per model id, for the picker's in-use marks
  // (82.16): `null` until the one read of the copy radio's first check answers
  // with them; a failure or a malformed body leaves it `null`, no mark, no line.
  const [modelUses, setModelUses] = useState<Record<string, string[]> | null>(
    null,
  )
  const modelReadRef = useRef(false)
  const [errors, setErrors] = useState<{
    id?: string
    server?: string
    from?: string
    carry?: string
  }>({})
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The sign-in in the form's dialog (17b.5: a 401 answers in the form).
  const [asking, setAsking] = useState(false)
  const [sent, setSent] = useState(false)
  // Gone before the names read answered: the page does not move (28 V2e.3).
  const alive = useRef(true)
  useEffect(() => {
    alive.current = true
    return () => {
      alive.current = false
    }
  }, [])
  // The note of a pool with nothing to choose (26.4): the create moves the focus
  // to its link, the control that answers the choose check (IP6a review R3).
  const noteRef = useRef<HTMLParagraphElement>(null)

  // The focus moves to Name when the form opens (26.4, as 17b.1).
  useEffect(() => {
    document.getElementById(nameId)?.focus()
    revealForm(document.getElementById(titleId)?.closest('form') ?? null)
  }, [nameId, titleId])

  // The carry candidates of the chosen source (brief 82 section 8): its row's
  // models in the file's order, the picker shown only when the copy radio is
  // checked, a source is chosen and every one of them is named (82.20: an
  // unnamed entry hides the picker, such a copy carries every entry as today).
  const candidates = rows.find((p) => p.id === from)?.models ?? []
  const pickerShown =
    source === 'copy' &&
    candidates.length > 0 &&
    candidates.every((id) => poolNames.nameOf('model', id) !== null)
  const checkedIds = carryPick ?? candidates

  /** One candidate toggled (82.14): the pick keeps the source's file order. */
  function toggleCarry(id: string, on: boolean) {
    const current = carryPick ?? candidates
    setCarryPick(
      on
        ? candidates.filter((c) => c === id || current.includes(c))
        : current.filter((c) => c !== id),
    )
    setErrors((e) => (e.carry === undefined ? e : { ...e, carry: undefined }))
  }

  /** The model list behind the in-use marks (82.16): one read for the form's
   *  life, when the copy radio is first checked; a failure, a malformed body or
   *  a 401 leaves it unread, no mark and no line, as an optional read. */
  async function readModelUses() {
    try {
      const reply = await call('/api/profiles/model')
      if (!reply.ok || !Array.isArray(reply.body)) return
      const uses: Record<string, string[]> = {}
      for (const row of reply.body) {
        if (
          isRecord(row) &&
          typeof row.id === 'string' &&
          Array.isArray(row.usedBy)
        )
          uses[row.id] = row.usedBy.filter(
            (user): user is string => typeof user === 'string',
          )
      }
      setModelUses(uses)
    } catch {
      // An optional read: no mark, no line.
    }
  }

  /** The create, the client checks first (26.4, in the CP.3 order the IP6a
   *  review R3 reads): an empty Name first, also when the pool has nothing to
   *  choose; then no server profile chosen, when there is a pool to choose
   *  from; then no server profile chosen from that pool. The Name is sent as
   *  typed; the manager answers its refusals (28 V2e.2). Each answers under its
   *  field, and the focus goes to the control that
   *  answers the check, after its words rendered (17b review D1): the name
   *  input, the select, and for a pool with nothing to choose the note's link
   *  to the server profiles, the control that does answer it. */
  function create() {
    if (sendingRef.current) return
    const id = name.trim()
    const chosen = server
    const copying = source === 'copy'
    const next: {
      id?: string
      server?: string
      from?: string
      carry?: string
    } = {}
    if (id === '') next.id = t('field-error-required')
    else if (!copying && servers.length === 0)
      // The pool has nothing to choose (26.4): Create answers the choose check,
      // the server profile being the one thing the profile cannot do without.
      next.server = t('field-error-choose')
    else if (copying && from === '') next.from = t('field-error-choose')
    // 82.18: the pick's own check, after the source's choose check: with every
    // candidate unchecked nothing is sent, the words go under the list and the
    // focus lands on the picker's first checkbox.
    else if (pickerShown && checkedIds.length === 0)
      next.carry = t('field-error-choose')
    else if (!copying && chosen === '') next.server = t('field-error-choose')
    if (
      next.id === undefined &&
      next.server === undefined &&
      next.from === undefined &&
      next.carry === undefined
    ) {
      setErrors({})
      setStatus('')
      // 82.15: `carry` rides only once any candidate is unchecked, the checked
      // ids in the source's file order; an untouched copy posts today's body.
      void send(
        id,
        copying
          ? checkedIds.length === candidates.length
            ? { from }
            : { from, carry: checkedIds }
          : { server: chosen },
      )
      return
    }
    // The words are in the DOM, and name the field, before the focus lands
    // (17b review D1). The carry error answers with the list, the words and
    // the focus together, the pick kept (brief 82 section 8, 82.18).
    flushSync(() => {
      setErrors(next)
    })
    const note =
      next.server !== undefined && servers.length === 0
        ? noteRef.current?.querySelector('a')
        : undefined
    if (note) note.focus()
    else
      document
        .getElementById(
          next.id !== undefined
            ? nameId
            : next.from !== undefined
              ? `${nameId}-copy`
              : next.carry !== undefined
                ? `${nameId}-carry-${candidates[0]}`
                : serverId,
        )
        ?.focus()
  }

  async function send(
    id: string,
    start: { server: string } | { from: string; carry?: string[] },
  ) {
    const hashAtSend = window.location.hash
    sendingRef.current = true
    setSent(true)
    setAlert(null)
    setStatus(t('create-creating'))
    let answer: Reply | undefined
    try {
      answer = await call('/api/profiles/instance', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify({ name: id, ...start }),
      })
    } catch {
      answer = undefined
    }
    const reply = answer
    const made =
      reply?.status === 201 && isRecord(reply.body) ? reply.body.id : undefined
    if (typeof made === 'string' && made !== '') {
      // The names are read before the page moves (28 V2e.3): a failed read still
      // goes on, and the form stays in its sending state until then.
      await poolNames.read().catch(() => false)
      // A hash moved while the names were read is a page change the unmount has
      // not reached yet (the hashchange event comes after this read answers).
      if (!alive.current || window.location.hash !== hashAtSend) {
        sendingRef.current = false
        return
      }
      window.location.hash = instanceProfileHref(made)
      return
    }
    sendingRef.current = false
    setSent(false)
    setStatus('')
    if (reply === undefined) {
      setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    if (reply.status === 201) {
      // A reply with no id is unknown, as a timeout is (28 V2e.3).
      setAlert({ text: t('create-unknown'), signIn: false })
      onReload()
      return
    }
    if (sessionEnded(reply)) {
      setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    const key = apiError(reply.body)?.key
    if (key === 'client-unavailable' || key === 'client-timeout') {
      // The manager did not answer, or did not answer in time: the list read
      // again says whether the profile is there (17b.5).
      setAlert({ text: t('create-unknown'), signIn: false })
      onReload()
      return
    }
    const refusal = refusalOf(reply.body, CREATE_REFUSALS)
    if (
      refusal !== undefined &&
      (refusal.key === 'comment-markers' ||
        isNameRefusal(refusal.key, refusal.field))
    ) {
      flushSync(() => setErrors({ id: refusal.text }))
      document.getElementById(nameId)?.focus()
      return
    }
    if (refusal !== undefined && refusal.field === 'server') {
      flushSync(() => setErrors({ server: refusal.text }))
      document.getElementById(serverId)?.focus()
      return
    }
    if (refusal !== undefined && refusal.field === 'from') {
      flushSync(() => setErrors({ from: refusal.text }))
      document.getElementById(`${nameId}-copy`)?.focus()
      return
    }
    // 82.19: the refusal on the carry field lands on the picker: the words
    // under the list, the focus on its first checkbox, the pick kept. The key
    // the manager answers for a carry id it refuses names the model; its text
    // names the model from the names store, never the raw arg, and any other
    // key reads as api-other.
    if (
      reply.status === 422 &&
      key !== undefined &&
      isRecord(reply.body) &&
      reply.body.field === 'carry'
    ) {
      const args = apiError(reply.body)?.args ?? []
      const text =
        key === 'no-instance-profile-model'
          ? t(
              'api-no-instance-profile-model',
              poolNames.nameOf('model', args[0] ?? '') ?? t('name-unread'),
            )
          : t('api-other', key)
      flushSync(() => {
        setErrors({ carry: text })
      })
      document.getElementById(`${nameId}-carry-${candidates[0]}`)?.focus()
      return
    }
    setAlert({
      text:
        refusal?.text ??
        (reply.status === 422 && key !== undefined
          ? t('api-other', key)
          : t('request-failed')),
      signIn: false,
    })
  }

  /** A sign-in in the form's dialog (17b.5): the form keeps what was typed and
   *  the focus returns to Create; nothing is sent again. */
  function signedIn(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setAsking(false)
      if (kept) setAlert(null)
    })
    if (!kept) return
    document.getElementById('create-button')?.focus()
  }

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById('session-sign-in')?.focus()
  }

  return (
    <>
      <form
        className="form-in-place"
        aria-labelledby={titleId}
        onSubmit={(e) => {
          e.preventDefault()
          create()
        }}
        onKeyDown={(e) => {
          // Escape closes the form, as Cancel does; not while a create runs.
          if (e.key === 'Escape' && !sendingRef.current) onClose()
        }}
      >
        <h2 id={titleId}>{t('instance-profiles-new-title')}</h2>
        <NameField
          id={nameId}
          error={errors.id}
          value={name}
          onValue={(v) => {
            setName(v)
            setErrors((e) => (e.id === undefined ? e : { ...e, id: undefined }))
            setStatus('')
          }}
        />
        <StartFromRadios
          id={nameId}
          source={source}
          onSource={(next) => {
            setSource(next)
            // 82.16: the model list behind the marks is read once, when the
            // copy radio is first checked, and kept for the form's life.
            if (next === 'copy' && !modelReadRef.current) {
              modelReadRef.current = true
              void readModelUses()
            }
          }}
          firstLabel={t('instance-profile-source-new')}
          copyLabel={t('instance-profile-source-copy')}
          showCopy={rows.length > 0}
        />
        <div className="field" hidden={source === 'copy'}>
          <div className="field-label">
            <label htmlFor={serverId}>
              {t('instance-profiles-column-server')}
            </label>
          </div>
          <div className="field-control">
            {servers.length === 0 ? (
              // No pool to choose from (26.4): the sentence with the link to
              // the server profiles, and Create answers the choose check by
              // moving the focus to that link (the IP6a review R3).
              <p ref={noteRef}>
                {t('instance-profile-no-server')}{' '}
                <a href="#/profiles/server">{t('nav-server-profiles')}</a>
              </p>
            ) : (
              <select
                id={serverId}
                value={server}
                {...(errors.server === undefined
                  ? {}
                  : {
                      'aria-invalid': true,
                      'aria-describedby': `${serverId}-error`,
                    })}
                onChange={(e) => {
                  setServer(e.target.value)
                  setErrors((prev) =>
                    prev.server === undefined
                      ? prev
                      : { ...prev, server: undefined },
                  )
                  setStatus('')
                }}
              >
                <option value="">{t('instance-profile-server-choose')}</option>
                {serverOptions.map((o) => (
                  <option key={o.id} value={o.id}>
                    {o.name}
                  </option>
                ))}
              </select>
            )}
          </div>
          {errors.server !== undefined && (
            <FieldError id={`${serverId}-error`} text={errors.server} />
          )}
        </div>
        {rows.length > 0 && (
          <CopyField
            id={`${nameId}-copy`}
            label={t('instance-profile-copy-from')}
            hint={t('instance-profile-copy-hint')}
            choose={t('instance-profile-copy-choose')}
            options={copyOptions(
              rows.map((p) => {
                const name = p.name ?? poolNames.nameOf('instance', p.id)
                return {
                  id: p.id,
                  name:
                    name === null ? null : engineLabel(engines, name, p.engine),
                  engine: p.engine,
                }
              }),
            )}
            value={from}
            error={errors.from}
            hidden={source !== 'copy'}
            onValue={(v) => {
              setFrom(v)
              // 82.14: a new source resets the pick to every candidate checked.
              setCarryPick(null)
              setErrors((e) =>
                e.from === undefined && e.carry === undefined
                  ? e
                  : { ...e, from: undefined, carry: undefined },
              )
              setStatus('')
            }}
          />
        )}
        {/* 82.13: the carry picker, below the CopyField: the lead and one row
            per candidate in the source's file order, each named by the names
            store and checked, then the in-use mark (82.16). The words of a
            check or a refusal sit under the list (82.18, 82.19). */}
        {pickerShown && (
          <>
            <p>{t('instance-profile-copy-carried')}</p>
            <ul className="check-list" role="list">
              {candidates.map((id) => {
                // The model's users other than the source (82.16): the
                // source's own listing is what makes the entry a candidate.
                const users = (modelUses?.[id] ?? []).filter(
                  (user) => user !== from,
                )
                return (
                  <li key={id}>
                    <Check
                      id={`${nameId}-carry-${id}`}
                      text={poolNames.nameOf('model', id) ?? ''}
                      checked={checkedIds.includes(id)}
                      onChange={(on) => toggleCarry(id, on)}
                      aria={
                        errors.carry === undefined
                          ? undefined
                          : { 'aria-describedby': `${nameId}-carry-error` }
                      }
                    />
                    {users.length > 0 && (
                      <span className="muted">
                        {t('instance-profile-copy-in-use')}
                        {users.map((user, n) => (
                          <Fragment key={user}>
                            {n === 0 ? ' ' : ', '}
                            <a href={instanceProfileHref(user)}>
                              {poolNames.nameOf('instance', user) ??
                                t('name-unread')}
                            </a>
                          </Fragment>
                        ))}
                      </span>
                    )}
                  </li>
                )
              })}
            </ul>
            {errors.carry !== undefined && (
              <FieldError id={`${nameId}-carry-error`} text={errors.carry} />
            )}
          </>
        )}
        <div className="save-actions">
          <button
            type="submit"
            id="create-button"
            className="primary"
            aria-disabled={sent || undefined}
          >
            {t('create-button')}
          </button>
          <button
            type="button"
            id="create-cancel"
            className="secondary"
            aria-disabled={sent || undefined}
            onClick={onClose}
          >
            {t('create-cancel')}
          </button>
        </div>
        <p role="status" className="save-status" aria-live="polite">
          {status}
        </p>
        {alert !== null && (
          <p role="alert" className="save-alert">
            {alert.text}
          </p>
        )}
        {alert?.signIn && (
          <button
            type="button"
            id="session-sign-in"
            className="secondary"
            onClick={() => setAsking(true)}
          >
            {t('session-sign-in')}
          </button>
        )}
      </form>
      {asking && (
        <Dialog title={t('signin-title')} onClose={closeAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={signedIn}
            onCancel={closeAsking}
          />
        </Dialog>
      )}
    </>
  )
}

/** The Name of the create form: one box named by its label, with the About
 *  toggle of its hint (fe/DESIGN.md 5.2). The box carries the field's id, so no
 *  `<id>-box` stands in the form (17b.1). */
function NameField({
  id,
  error,
  value,
  onValue,
}: {
  id: string
  /** The refusal's text under the box, when there is one. */
  error: string | undefined
  value: string
  onValue: (value: string) => void
}) {
  const [open, setOpen] = useState(false)
  const hintId = `${id}-hint`
  const label = t('instance-profile-name')
  return (
    <div className="field">
      <div className="field-label">
        <label htmlFor={id}>{label}</label>
        <HintToggle
          label={label}
          open={open}
          hintId={hintId}
          onToggle={() => setOpen((o) => !o)}
        />
      </div>
      <Hint id={hintId} text={t('instance-profile-name-hint')} open={open} />
      <div className="field-control">
        <input
          id={id}
          type="text"
          spellCheck={false}
          autoCorrect="off"
          autoComplete="off"
          {...(error === undefined
            ? {}
            : { 'aria-invalid': true, 'aria-describedby': `${id}-error` })}
          value={value}
          onChange={(e) => onValue(e.target.value)}
        />
      </div>
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
    </div>
  )
}
