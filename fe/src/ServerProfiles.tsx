// The Server profiles page (#/profiles/server, signed in): the pool read once
// each time the page opens from GET /api/profiles/server, one row per profile
// in the reply's order, the id a link to its page and the instance it runs a
// link to that page. The columns do not sort: the pool is a handful of files,
// and the row's own link is where the detail is
// (fe/briefs/16-server-profiles-and-instances.md, 17a.1 to 17a.4). The list's
// read is its own: `readServerProfiles`, the tags pill's silent read, stays as
// it is (17a.3). The pool is also where a profile is made: the Create form in
// place of 17b, disclosed by the list's + at the end of the list (17b2.1,
// fe/DESIGN.md 5.2 "Icon buttons of a list").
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
import { EngineRadios, EnginesUnread } from './EngineChoice.tsx'
import { engineName, LLAMA, STRATA, useEngines } from './engines.ts'
import { FieldError, Hint, HintToggle } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { useNames } from './names.ts'
import { NamesFailed, statusWithNames } from './NamesFailed.tsx'
import PageHeading from './PageHeading.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { isNameRefusal, refusalOf, type RefusalTable } from './refusal.ts'
import {
  CopyField,
  copyOptions,
  StartFromRadios,
  type CopyOption,
  type Source,
} from './StartFrom.tsx'
import {
  ConfirmRow,
  DeleteReasons,
  RowDelete,
  useRowDelete,
} from './RowDelete.tsx'
import { instanceProfileHref, serverProfileHref } from './route.ts'
import SignIn from './SignIn.tsx'
import type { Session, SignedOut } from './session.ts'
import { Lines, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'
import { revealForm } from './revealForm.ts'

/** One row of the pool, as the page reads it. */
type ServerProfile = {
  id: string
  /** The row's own name, when the pool gives one (28 V2a.5); the store's otherwise. */
  name?: string
  /** The engine the profile runs on (98.B3: llama.cpp when the reply names none). */
  engine: string
  /** False when the engine is no longer installed (98.10). */
  engineAvailable: boolean
  tags: string[]
  /** The instance profiles that name it, in the pool's order (26.16). */
  usedBy: string[]
}

/** The row of a reply body, null when the item names nothing to open: an id
 * that is not a non-empty string has no page (17a.4). */
function rowOf(value: unknown): ServerProfile | null {
  if (typeof value !== 'object' || value === null) return null
  const item = value as Record<string, unknown>
  if (typeof item.id !== 'string' || item.id === '') return null
  return {
    id: item.id,
    name: typeof item.name === 'string' ? item.name : undefined,
    engine: typeof item.engine === 'string' ? item.engine : LLAMA,
    engineAvailable: item.engineAvailable !== false,
    tags: Array.isArray(item.tags)
      ? item.tags.filter((tag): tag is string => typeof tag === 'string')
      : [],
    usedBy: Array.isArray(item.usedBy)
      ? item.usedBy.filter((one): one is string => typeof one === 'string')
      : [],
  }
}

/** What the read gave: the rows, the error of its message, or the session. */
type Answer =
  | ServerProfile[]
  | { error: 'client-unavailable' | 'failed' }
  | 'signed-out'
  | 'revoked'

async function readServerPool(): Promise<Answer> {
  try {
    const reply = await call('/api/profiles/server')
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      return apiError(reply.body)?.key === 'client-unavailable'
        ? { error: 'client-unavailable' }
        : { error: 'failed' }
    }
    if (!Array.isArray(reply.body)) return { error: 'failed' }
    return reply.body
      .map(rowOf)
      .filter((row): row is ServerProfile => row !== null)
  } catch {
    return { error: 'failed' }
  }
}

export default function ServerProfiles({
  onSignedOut,
  onRenewed,
}: {
  /** The session a read says is gone. */
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the form's dialog: true when the page stays. */
  onRenewed: (session: Session) => boolean
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The names of the rows (28 V2a.1): read again whenever the pool is.
  const readNames = useNames().read

  // The arrival focus (fe/DESIGN.md 2.3, 16 17a.1): the shell raises its focus
  // request on a navigation, and the session read that brings this page is an
  // arrival too, so the page gives its h1 the focus when it opens.
  useEffect(() => {
    document.getElementById('page-heading')?.focus()
  }, [])

  useEffect(() => {
    let live = true
    readServerPool().then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
    return () => {
      live = false
    }
  }, [onSignedOut])

  /** The pool read again for the rows already on screen: the page never goes
   * back to the skeleton, so a create the manager could not answer (17b.5) is
   * answered by the list, and the form the reader was typing stays open. */
  const reload = useCallback(() => {
    void readNames()
    readServerPool().then((a) => {
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
  }, [onSignedOut, readNames])

  /** The pool read again by a row delete (22 D4.7): the same read, and the ids
   * it brought, so the list knows whether the row is there. */
  const reread = useCallback(async (): Promise<string[] | null> => {
    const a = await readServerPool()
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return null
    }
    setAnswer(a)
    return Array.isArray(a) ? a.map((p) => p.id) : null
  }, [onSignedOut])

  /** Read again, after a failed read (23 A9.2): the answer on screen, then the
   * focus on the h1. */
  const readAgain = useCallback(async () => {
    const a = await readServerPool()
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
      <PageHeading text={t('server-profiles-title')} />
      <section>
        <p className="intro">{t('server-profiles-intro')}</p>
        <Body
          answer={answer}
          onRenewed={onRenewed}
          onReload={reload}
          onReread={reread}
          onReadAgain={readAgain}
        />
      </section>
    </>
  )
}

/** The list's own line, then the table with a − per row, then the opener of the
 * create form after it, or the message in the table's place (17b2.1: the + is at
 * the end of the list). The − and its confirm row are 22 D4: the words of a
 * delete land on the line above the table, and the pool is read again in place. */
function Body({
  answer,
  onRenewed,
  onReload,
  onReread,
  onReadAgain,
}: {
  answer: Answer | undefined
  onRenewed: (session: Session) => boolean
  onReload: () => void
  onReread: () => Promise<string[] | null>
  onReadAgain: () => Promise<void>
}) {
  const uid = useId()
  const names = useNames()
  /** A row's name by its id: its own, else the store's (28 V2a.5). */
  const nameFor = (id: string) =>
    (Array.isArray(answer)
      ? answer.find((p) => p.id === id)?.name
      : undefined) ?? names.nameOf('server', id)
  // The list's own lines, above the table (22 D4.6).
  const [status, setStatus] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  // The sign-in the group's 401 asks for (22 D4.7): the dialog of the create form.
  const [asking, setAsking] = useState(false)
  const engines = useEngines()
  // The rows a delete removed: a 204 takes the row out with no read (22 D4.6),
  // and the next read of the pool replaces the list.
  const [removed, setRemoved] = useState<string[]>([])
  const rows = Array.isArray(answer)
    ? answer.filter((p) => !removed.includes(p.id))
    : []
  const del = useRowDelete({
    path: (id) => `/api/profiles/server/${encodeURIComponent(id)}`,
    deleted: (id) =>
      t('server-profiles-deleted', nameFor(id) ?? t('name-unread')),
    remove: (id) => setRemoved((ids) => [...ids, id]),
    reread: onReread,
    order: rows.map((p) => p.id),
    minus: (id) => document.getElementById(`${uid}-delete-${id}`),
    // The list's own control: the + of the create, after the table (22 D4.6).
    lastResort: () => document.getElementById('server-profiles-new'),
    onStatus: setStatus,
    onAlert: setAlert,
    onSignIn: () => setAsking(true),
  })

  // The first names read is awaited with the rows (28 V2a.3).
  if (answer === undefined || names.names === null) {
    // The rows' skeleton (17a.3): three lines in the table's place, the read's
    // words in the DOM and out of sight from the first frame. No opener: a
    // profile is made in a pool that is there (17b.1).
    return (
      <Loading text={t('server-profiles-loading')} shape={<Lines n={3} />} />
    )
  }
  if (answer === 'signed-out' || answer === 'revoked') {
    return <LoadingText text={t('server-profiles-loading')} />
  }
  if (!Array.isArray(answer)) {
    return (
      <>
        <p>
          {answer.error === 'client-unavailable'
            ? t('api-client-unavailable')
            : t('server-profiles-failed')}
        </p>
        <ReadAgain onRead={onReadAgain} />
      </>
    )
  }
  /** The pool the read gave empty: the message in the table's place (17a.3). A
   * pool emptied by the reader's own deletes keeps the table, whose rows the
   * list is answering for (22 D4.6). */
  const empty = rows.length === 0 && removed.length === 0
  /** A name the read did not give (28 V2a.4): the row's own, or a reference's. */
  const unread = rows.some(
    (p) =>
      (p.name ?? names.nameOf('server', p.id)) === null ||
      p.usedBy.some((one) => names.nameOf('instance', one) === null),
  )

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById('session-sign-in')?.focus()
  }

  /** A sign-in in the dialog: the list keeps its rows, the words of the refusal
   * go with the dialog, and the focus returns to the Sign in (22 D4.7). */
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
        {statusWithNames(status, unread, names.reading)}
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
        <p>{t('server-profiles-empty')}</p>
      ) : (
        <div className="table-scroll">
          <table className="server-profiles" aria-labelledby="page-heading">
            <thead>
              <tr>
                <th scope="col">{t('server-profiles-column-name')}</th>
                <th scope="col">{t('server-profiles-column-tags')}</th>
                <th scope="col">{t('server-profiles-column-used-by')}</th>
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
                const name = p.name ?? names.nameOf('server', p.id)
                return (
                  <Fragment key={p.id}>
                    <tr>
                      <td>
                        <a href={serverProfileHref(p.id)}>
                          {name ?? t('name-unread')}
                        </a>
                        {engines.showEngine(p.engine) && (
                          // The engine as the name cell's second line (98.7).
                          <div className="engine-line">
                            {p.engineAvailable
                              ? engineName(p.engine)
                              : t(
                                  'model-profiles-engine-not-available',
                                  engineName(p.engine),
                                )}
                          </div>
                        )}
                        {p.tags.length > 0 && (
                          <span className="muted">{p.tags.join(', ')}</span>
                        )}
                      </td>
                      <td>{p.tags.join(', ')}</td>
                      <td>
                        {p.usedBy.length === 0 ? (
                          <span className="muted">
                            {t('server-profiles-unused')}
                          </span>
                        ) : (
                          // The instance profiles that name it, each a link
                          // named by the profile's name (26.16, 28 V2a.2).
                          p.usedBy.map((one, n) => (
                            <Fragment key={one}>
                              {n > 0 && ', '}
                              <a href={instanceProfileHref(one)}>
                                {names.nameOf('instance', one) ??
                                  t('name-unread')}
                              </a>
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
                            'server-profiles-delete-row',
                            name ?? t('name-unread'),
                          )}
                          reason={
                            name === null
                              ? t('names-failed')
                              : p.usedBy.length === 0
                                ? null
                                : t('server-profiles-delete-in-use')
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
                        columns={4}
                        question={t(
                          'server-profiles-delete-question',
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
        options={copyOptions(
          rows.map((p) => ({
            id: p.id,
            name: p.name ?? names.nameOf('server', p.id),
            engine: p.engine,
          })),
        )}
        onRenewed={onRenewed}
        onReload={onReload}
      />
      {/* The reasons the disabled − describe (22 D4.2): out of the cells, and
          after the list's own controls, so the line is all that stands above
          the table and the + keeps its place after the box. */}
      <DeleteReasons
        items={rows
          .filter(
            (p) =>
              (p.name ?? names.nameOf('server', p.id)) === null ||
              p.usedBy.length > 0,
          )
          .map((p) => ({
            id: `${uid}-delete-${p.id}`,
            // A name the read did not give wins over the use (28 V2a.4).
            reason:
              (p.name ?? names.nameOf('server', p.id)) === null
                ? t('names-failed')
                : t('server-profiles-delete-in-use'),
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
 * t() call, as every page's table is (fe/briefs/16-...md, 17b.5). The field a
 * refusal marks is the one the reply names, so the table names none. */
const CREATE_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'server-profile-bad-id':
        return t('api-server-profile-bad-id', ...args)
      case 'profile-bad-name':
        return t('api-profile-bad-name', ...args)
      case 'profile-name-taken':
        return t('api-profile-name-taken', ...args)
      case 'comment-markers':
        return t('api-comment-markers', ...args)
      case 'not-whole-number-in-range':
        return t('api-not-whole-number-in-range', ...args)
      case 'unknown-engine':
        return t('api-unknown-engine', ...args)
      case 'client-server-profile-exists':
        return t('api-client-server-profile-exists', ...args)
      case 'no-server-profile-named':
        return t('api-no-server-profile-named', ...args)
      default:
        return undefined
    }
  },
  field: () => undefined,
}

/** The create form in place (fe/DESIGN.md 5.2, 16 17b.1 to 17b.5): the opener
 * discloses a form right after it, whose one field is the Name (26.16: the
 * port is the instance's). Everything the reader typed is the form's own, so
 * closing it clears all of it. */
function Create({
  options,
  onRenewed,
  onReload,
}: {
  /** The named profiles of the pool: what a copy can start from. */
  options: CopyOption[]
  onRenewed: (session: Session) => boolean
  onReload: () => void
}) {
  const uid = useId()
  const nameId = `${uid}-name`
  const opener = useRef<HTMLButtonElement>(null)
  const [open, setOpen] = useState(false)
  // A create is in flight: the form stays open with it (17b review R1).
  const sendingRef = useRef(false)

  /** Cancel, or the opener pressed again: the form goes, its fields, errors and
   * alert with it, and the focus returns to the opener (17b.2). While a create
   * runs nothing closes: the form, its status line and the request stay as they
   * are, and the focus does not move (17b review R1). */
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
        id="server-profiles-new"
        className="ot-add"
        aria-expanded={open}
        onClick={() => (open ? close() : setOpen(true))}
      >
        <Icon name="plus" />
        <span className="visually-hidden">{t('server-profiles-new')}</span>
      </button>
      {open && (
        <CreateForm
          nameId={nameId}
          options={options}
          sendingRef={sendingRef}
          onClose={close}
          onRenewed={onRenewed}
          onReload={onReload}
        />
      )}
    </>
  )
}

/** The form itself, mounted while it is open: its Name, the two buttons, the
 * status line and the alert place (17b.1). */
function CreateForm({
  nameId,
  options,
  sendingRef,
  onClose,
  onRenewed,
  onReload,
}: {
  nameId: string
  options: CopyOption[]
  /** Set while the POST runs, read by the close (17b review R1). */
  sendingRef: { current: boolean }
  onClose: () => void
  onRenewed: (session: Session) => boolean
  onReload: () => void
}) {
  const uid = useId()
  const titleId = `${uid}-title`
  const [name, setName] = useState('')
  const [source, setSource] = useState<Source>('first')
  const [from, setFrom] = useState('')
  // The engine the profile is made for (98.3); llama.cpp until another is chosen.
  const [engine, setEngine] = useState(LLAMA)
  const engines = useEngines()
  const [errors, setErrors] = useState<{ id?: string; from?: string }>({})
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
  const names = useNames()
  // The copy choice lists the profiles of the chosen engine only (98.4).
  const offered = options.filter((o) => (o.engine ?? LLAMA) === engine)

  /** A new engine: the copy choice and its error go, the Name and the focus stay (98.4). */
  function chooseEngine(next: string) {
    setEngine(next)
    setSource('first')
    setFrom('')
    setErrors((e) => (e.from === undefined ? e : { ...e, from: undefined }))
  }

  // The focus moves to Name when the form opens (17b.1).
  useEffect(() => {
    document.getElementById(nameId)?.focus()
    revealForm(document.getElementById(titleId)?.closest('form') ?? null)
  }, [nameId, titleId])

  /** The create, the client checks first (17b.3): an empty Name answers under
   * its field, after its error rendered. */
  function create() {
    if (sendingRef.current) return
    const id = name.trim()
    const copying = source === 'copy'
    const next: { id?: string; from?: string } = {}
    if (id === '') next.id = t('field-error-required')
    else if (copying && from === '') next.from = t('field-error-choose')
    if (next.id !== undefined || next.from !== undefined) {
      flushSync(() => setErrors(next))
      document
        .getElementById(next.id !== undefined ? nameId : `${nameId}-copy`)
        ?.focus()
      return
    }
    setErrors({})
    void send(id, copying ? from : null)
  }

  async function send(id: string, copyOf: string | null) {
    sendingRef.current = true
    const hashAtSend = window.location.hash
    setSent(true)
    setAlert(null)
    setStatus(t('create-creating'))
    // A create that names another engine reads the engines again: the answer
    // may say the list was stale (98.1).
    if (engine !== LLAMA) void engines.read()
    let answer: Reply | undefined
    try {
      answer = await call('/api/profiles/server', {
        method: 'POST',
        headers: { 'Content-Type': 'application/json' },
        body: JSON.stringify(
          copyOf === null
            ? { engine, name: id }
            : { engine, name: id, from: copyOf },
        ),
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
      await names.read().catch(() => false)
      // A hash moved while the names were read is a page change the unmount has
      // not reached yet (the hashchange event comes after this read answers).
      if (!alive.current || window.location.hash !== hashAtSend) {
        sendingRef.current = false
        return
      }
      window.location.hash = serverProfileHref(made)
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
      // again says whether the profile is there (17b.5, 16 17f.10).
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
      // The text is in the DOM, and names the field, before the focus lands (17b review D1).
      flushSync(() => setErrors({ id: refusal.text }))
      document.getElementById(nameId)?.focus()
      return
    }
    if (refusal !== undefined && refusal.field === 'from') {
      flushSync(() => setErrors({ from: refusal.text }))
      document.getElementById(`${nameId}-copy`)?.focus()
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
   * the focus returns to Create; nothing is sent again. */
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
        <h2 id={titleId}>{t('server-profiles-new-title')}</h2>
        {engines.unread && <EnginesUnread onRead={engines.read} />}
        <CreateField
          id={nameId}
          label={t('server-profile-name')}
          hint={t('server-profile-name-hint')}
          error={errors.id}
          value={name}
          onValue={(v) => {
            setName(v)
            setErrors((e) => (e.id === undefined ? e : { ...e, id: undefined }))
          }}
        />
        {engines.ids.length >= 2 && (
          <EngineRadios
            id={nameId}
            ids={engines.ids}
            engine={engine}
            onEngine={chooseEngine}
          />
        )}
        {/* One radio asks no question: Strata with nothing to copy has no
            Start from (106.22). */}
        {(engine !== STRATA || offered.length > 0) && (
          <StartFromRadios
            id={nameId}
            source={source}
            onSource={setSource}
            firstLabel={
              engine === STRATA
                ? t('model-source-defaults')
                : t('server-source-defaults')
            }
            copyLabel={t('server-source-copy')}
            showCopy={offered.length > 0}
          />
        )}
        {offered.length > 0 && (
          <CopyField
            id={`${nameId}-copy`}
            label={t('server-profile-copy-from')}
            hint={t('server-profile-copy-hint')}
            choose={t('server-profile-copy-choose')}
            options={offered}
            value={from}
            error={errors.from}
            hidden={source !== 'copy'}
            onValue={(v) => {
              setFrom(v)
              setErrors((e) =>
                e.from === undefined ? e : { ...e, from: undefined },
              )
            }}
          />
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

/** A field of the create form: one box named by its label, with the About
 * toggle of its hint (fe/DESIGN.md 5.2). The box carries the field's id, so no
 * `<id>-box` stands in the form (17b.1). */
function CreateField({
  id,
  label,
  hint,
  error,
  value,
  inputMode,
  onValue,
}: {
  id: string
  label: string
  hint: string
  /** The refusal's text under the box, when there is one. */
  error: string | undefined
  value: string
  /** The keypad of a port (17b.1). */
  inputMode?: 'numeric'
  onValue: (value: string) => void
}) {
  const [open, setOpen] = useState(false)
  const hintId = `${id}-hint`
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
      <Hint id={hintId} text={hint} open={open} />
      <div className="field-control">
        <input
          id={id}
          type="text"
          spellCheck={false}
          autoCorrect="off"
          autoComplete="off"
          inputMode={inputMode}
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
