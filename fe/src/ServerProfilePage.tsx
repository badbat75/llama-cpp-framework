// One server profile's page (#/profiles/server/<id>, signed in): the back link,
// the id, the instance that runs the profile, the Delete of a profile no
// instance runs, and the Server form, moved here from the instance page
// (fe/briefs/16-server-profiles-and-instances.md, 16 17a.5 to 17a.9 and 17b.6
// to 17b.9). The file is GET /api/profiles/server/{id}: today's server document
// plus `instance`, the instance that runs it, and the save and the delete go to
// the same route.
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
} from './api.ts'
import { interfacesIn } from './BindChoice.tsx'
import Dialog from './Dialog.tsx'
import { readGpuRead, type GpuRead } from './GpuSplit.tsx'
import { Icon } from './Icon.tsx'
import { engineName, LLAMA, useEngines } from './engines.ts'
import PageHeading from './PageHeading.tsx'
import { ReadAgain } from './ReadAgain.tsx'
import { statusWithNames, useReadAgainFocus } from './NamesFailed.tsx'
import { useNames, writeName } from './names.ts'
import { profileNameFailure, useNameEdit } from './NameEdit.tsx'
import { instanceProfileHref, modelProfileIdUnreadable } from './route.ts'
import { deleteRow } from './RowDelete.tsx'
import SignIn from './SignIn.tsx'
import ServerForm, {
  type IfaceRead,
  type PageDelete,
  type Runs,
  type ServerDoc,
  withholdsKey,
} from './ServerForm.tsx'
import { CardBox, Line, Loading, LoadingText } from './Skeleton.tsx'
import StrataServerForm from './StrataServerForm.tsx'
import type { Session, SignedOut } from './session.ts'
import { t } from './strings.ts'

/** What the read gave: the document and who runs it, or the key of the message
 * saying why not. */
type Answer =
  | { doc: ServerDoc; usedBy: string[] }
  | {
      error:
        | 'client-not-authorized'
        | 'client-unavailable'
        | 'client-no-server-profile'
        | 'failed'
    }
  | 'signed-out'
  | 'revoked'

/** The server document of the instance that runs the profile, as the form reads
 * it (fe/briefs/01-server.md, section 2.5). */
function isServerDoc(value: unknown): value is ServerDoc {
  if (!isRecord(value)) return false
  const { values, defaults, interfaces } = value
  // A Strata profile has no node interfaces: its address is the instance's (98b).
  if (value.engine === 'strata') return isRecord(values) && isRecord(defaults)
  return (
    isRecord(values) &&
    isRecord(defaults) &&
    Array.isArray(interfaces) &&
    interfaces.every(
      (i) =>
        isRecord(i) &&
        typeof i.value === 'string' &&
        typeof i.label === 'string',
    )
  )
}

/** The document's `usedBy`: the instance profiles that name the profile, in
 * the pool's order; none is a profile no instance profile uses (26.16). */
function usedBy(body: Record<string, unknown>): string[] {
  return Array.isArray(body.usedBy)
    ? body.usedBy.filter((one): one is string => typeof one === 'string')
    : []
}

async function readProfile(id: string): Promise<Answer> {
  try {
    const reply = await call(`/api/profiles/server/${encodeURIComponent(id)}`)
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (reply.status === 404) return { error: 'client-no-server-profile' }
    if (!reply.ok) {
      const key = apiError(reply.body)?.key
      switch (key) {
        case 'client-not-authorized':
        case 'client-unavailable':
        case 'client-no-server-profile':
          return { error: key }
        default:
          return { error: 'failed' }
      }
    }
    return isServerDoc(reply.body)
      ? { doc: reply.body, usedBy: usedBy(reply.body) }
      : { error: 'failed' }
  } catch {
    return { error: 'failed' }
  }
}

/** The page's Server form is never restarted from the page: no run control
 * stands here (16 17a.5), so the save's "restart" message stays until the next
 * edit (16 17a.7). */
const NO_RUNS: Runs = { started: 0, settled: 0 }

export default function ServerProfilePage({
  id,
  onSignedOut,
  onRenewed,
  onDirty,
  nameOf,
  onInstances,
}: {
  /** The id from the address. */
  id: string
  onSignedOut: (reason: SignedOut) => void
  /** A sign-in in the bar's dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** The name of an instance by its id, for the form's restart offer (16
   * 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // The names of the instance profiles the Used by row names (28 V2b.3).
  const names = useNames()
  const engines = useEngines()
  // Raised by the bar's Reload: `reads` starts the read again, `asked` holds the
  // profile the read was asked for.
  const [reads, setReads] = useState(0)
  // The newest read of the file: a name read that lands after it is dropped (28 V2b.2, round 4 F5).
  const newest = useRef(0)
  const asked = useRef<string | null>(null)
  // The sign-ins in the bar's dialog (16 17a.7): `rereads` remounts the form and
  // reads the file again for the new session, `dropped` says the edits went with
  // it, `kept` counts the sign-ins that kept the page (ends the alert).
  const [signIns, setSignIns] = useState({
    rereads: 0,
    dropped: false,
    kept: 0,
  })
  // The rename's answers (28 V2d): `renames` counts the reads a rename took, so
  // the form adopts a revision only from one of them; the sign-in its 401 asks for.
  const [renames, setRenames] = useState(0)
  const [renameAsking, setRenameAsking] = useState(false)
  // Whether the form on screen has edits to lose.
  const dirty = useRef(false)
  // The Confirm in place of the delete (16 17b.7 to 17b.9), and the delete's
  // own answers: its status line, its alert, and the sign-in in its dialog.
  const [confirming, setConfirming] = useState(false)
  // True while the delete runs: the group's two buttons go inactive (17b.8).
  const [deleting, setDeleting] = useState(false)
  // A second press while one runs sends nothing.
  const sendingDelete = useRef(false)
  const [deleteStatus, setDeleteStatus] = useState('')
  const [deleteAlert, setDeleteAlert] = useState<{
    text: string
    signIn: boolean
  } | null>(null)
  // The sign-in in the confirm's dialog (16 17b.9).
  const [asking, setAsking] = useState(false)
  // True once the file is gone: the page is the one paragraph of 17b.8.
  const [deleted, setDeleted] = useState(false)
  // The delete's 409 outlives the group: the read again takes the delete with
  // it, so the in-use text stays in a paragraph of its own, after the Used by
  // list (17b review D2).
  const [inUse, setInUse] = useState<string | null>(null)
  // The delete's 404: the page reads again and the focus goes to the paragraph
  // saying the profile is not there (17b review D2).
  const [focusMissing, setFocusMissing] = useState(false)
  const opener = useRef<HTMLButtonElement>(null)
  // The host's GPUs, read beside the profile and never held back (27 R5.4). The
  // session rule of the profile read applies to a 401 or a 403 (27 R5.5).
  const [devices, setDevices] = useState<GpuRead | undefined>(undefined)
  const [devicesReading, setDevicesReading] = useState(false)
  const applyDevices = useCallback(
    (read: GpuRead) => {
      if (read.kind === 'signed-out' || read.kind === 'revoked') {
        onSignedOut(read.kind === 'revoked' ? 'revoked' : 'ended')
        return
      }
      setDevices(read)
    },
    [onSignedOut],
  )
  useEffect(() => {
    let live = true
    readGpuRead().then((read) => {
      if (live) applyDevices(read)
    })
    return () => {
      live = false
    }
  }, [applyDevices])
  const mounted = useRef(true)
  useEffect(() => {
    mounted.current = true
    return () => {
      mounted.current = false
    }
  }, [])
  const readDevicesAgain = useCallback(() => {
    setDevicesReading(true)
    readGpuRead().then((read) => {
      if (!mounted.current) return
      setDevicesReading(false)
      applyDevices(read)
    })
  }, [applyDevices])

  // The node's interfaces, read beside the profile and never held back
  // (brief 72 1.3): the Bootstrap interface field picks from them, the read
  // happening once at arrival and by Read again alone. A 401 or a 403 ends
  // the session as the profile read's does.
  const [ifaces, setIfaces] = useState<IfaceRead>({
    read: 'pending',
    list: [],
  })
  const [ifacesReading, setIfacesReading] = useState(false)
  /** One read of the interfaces: the state it leaves, or the session's end. */
  const readIfaces = useCallback(async (): Promise<
    { kind: 'read'; state: IfaceRead } | { kind: 'session'; revoked: boolean }
  > => {
    let reply
    try {
      reply = await call('/api/node/interfaces')
    } catch {
      return { kind: 'read', state: { read: 'failed', list: [] } }
    }
    if (sessionEnded(reply) || sessionRevoked(reply))
      return { kind: 'session', revoked: sessionRevoked(reply) }
    const list = interfacesIn(reply.body)
    return {
      kind: 'read',
      state:
        list === null ? { read: 'failed', list: [] } : { read: 'ok', list },
    }
  }, [])
  useEffect(() => {
    let live = true
    readIfaces().then((read) => {
      if (!live) return
      if (read.kind === 'session') {
        onSignedOut(read.revoked ? 'revoked' : 'ended')
        return
      }
      setIfaces(read.state)
    })
    return () => {
      live = false
    }
  }, [readIfaces, onSignedOut])
  const readIfacesAgain = useCallback(() => {
    setIfacesReading(true)
    readIfaces().then((read) => {
      if (!mounted.current) return
      setIfacesReading(false)
      if (read.kind === 'session') {
        onSignedOut(read.revoked ? 'revoked' : 'ended')
        return
      }
      setIfaces(read.state)
    })
  }, [readIfaces, onSignedOut])

  // The arrival focus (fe/DESIGN.md 2.3, 16 17a.5): the shell raises its focus
  // request on a navigation, and the session read that brings this page is an
  // arrival too, so the page gives its h1 the focus when it opens.
  useEffect(() => {
    document.getElementById('page-heading')?.focus()
  }, [])

  useEffect(() => {
    // `.` and `..` are sent to no read at all (16 17a.1): the page says there is
    // no such server profile, as a 404 would.
    if (modelProfileIdUnreadable(id)) return
    // The read a Reload asked for is the one asked for THIS profile: the mark is
    // spent here, so it cannot outlive the profile that asked for it.
    const reload = asked.current === id
    asked.current = null
    let live = true
    readProfile(id).then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked') {
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
        return
      }
      setAnswer(a)
      // The read answers the page like a first visit, so the focus goes to the
      // page's h1.
      if (reload) document.getElementById('page-heading')?.focus()
    })
    return () => {
      live = false
    }
  }, [id, onSignedOut, reads])

  const trackDirty = useCallback(
    (d: boolean) => {
      dirty.current = d
      onDirty(d)
    },
    [onDirty],
  )

  /** Reads the file again, the edits discarded: the form gives place to the
   * page's loading status until the read lands. */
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
    const a = await readProfile(id)
    if (a === 'signed-out' || a === 'revoked') {
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      return false
    }
    // After an accepted rename (28 V2d N1, N3): a document is adopted whole, the
    // form taking its revision (ServerForm); a gone profile shows the gone state
    // with the focus on the h1; any other failure keeps the form and shows the
    // name the write sent.
    if (adopt && mine === newest.current) {
      if (typeof a === 'object' && 'doc' in a) {
        flushSync(() => {
          setAnswer(a)
          setRenames((n) => n + 1)
        })
        return true
      }
      if (
        typeof a === 'object' &&
        'error' in a &&
        a.error === 'client-no-server-profile'
      ) {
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
  function showName(name: ServerDoc['name']) {
    flushSync(() =>
      setAnswer((now) =>
        typeof now === 'object' && now !== null && 'doc' in now
          ? { ...now, doc: { ...now.doc, name } }
          : now,
      ),
    )
  }

  /** The file read again beside what is on screen, the page keeping its form
   * and the confirm its alert: the read of a 409 and a 404 answers the row the
   * refusal speaks of (16 17b.9). */
  function reread() {
    newest.current += 1
    setReads((n) => n + 1)
  }

  /** A sign-in in the bar's dialog: the form stays for the same user; for
   * another one its edits are dropped and the file is read again. */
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

  // The paragraph of a delete that went through takes the focus (16 17b.8).
  useEffect(() => {
    if (deleted) document.getElementById('server-profile-deleted')?.focus()
  }, [deleted])

  // The refusal outlives the group: the bar's paragraph keeps its words, and
  // the focus moves to the Delete the bar leaves switched off, so the focus
  // does not end on the body (17b review D2, 22 D4.11).
  useEffect(() => {
    if (inUse !== null) {
      opener.current?.focus()
    } else if (focusMissing) {
      document.getElementById('server-profile-missing')?.focus()
    }
  }, [inUse, focusMissing, answer])

  /** Cancel, or Escape: the group goes and the focus returns to the opener;
   * Escape is inert while the delete runs (16 17b.7). While the delete runs
   * nothing closes: the group, its question and its status line stay as they
   * are and the focus does not move (17b review R1). */
  function closeConfirm() {
    if (sendingDelete.current) return
    setConfirming(false)
    setDeleteAlert(null)
    setDeleteStatus('')
    setInUse(null)
    opener.current?.focus()
  }

  /** The delete (16 17b.8): `DELETE` of the profile's file, its answers
   * 16 17b.9. The words are the list delete's (`deleteRow`, 22 D4.7): the page
   * only says where each answer goes on this page, the group and the bar's own
   * paragraph, as the model profile page does. */
  async function doDelete() {
    if (sendingDelete.current) return
    sendingDelete.current = true
    setDeleting(true)
    setDeleteAlert(null)
    setInUse(null)
    setFocusMissing(false)
    setDeleteStatus(t('confirm-deleting'))
    const answer = await deleteRow(
      `/api/profiles/server/${encodeURIComponent(id)}`,
    )
    sendingDelete.current = false
    setDeleting(false)
    setDeleteStatus('')
    if (answer.kind === 'done') {
      // The file is gone: the page is the paragraph saying so (16 17b.8).
      setDeleted(true)
      return
    }
    if (answer.kind === 'group') {
      // The group keeps the words and the verb stays active (16 17b.9).
      setDeleteAlert({ text: answer.text, signIn: answer.signIn })
      return
    }
    setDeleteAlert({ text: answer.text, signIn: false })
    if (answer.focus === 'row') {
      // An instance took the profile while the page was open: the alert says
      // so, and the read again names that instance (16 17b.9). The read again
      // takes the delete and its group with it, so the words go on living in
      // the bar's own paragraph, and the focus moves to the Delete the bar
      // leaves switched off (17b review D2, 22 D4.11).
      setInUse(answer.text)
      reread()
      return
    }
    // The profile is gone, or the manager did not answer in time: the read
    // again shows the page that says so, and that page's paragraph takes the
    // focus (16 17f.10, 17b review D2).
    setFocusMissing(true)
    reread()
  }

  /** A sign-in in the confirm's dialog (16 17b.9): the page keeps what it
   * holds, the group stays open and the focus returns to the verb; nothing is
   * sent again. */
  function signedIn(session: Session) {
    const kept = renewed(session)
    flushSync(() => {
      setAsking(false)
      if (kept) setDeleteAlert(null)
    })
    if (!kept) return
    document.getElementById('confirm-delete')?.focus()
  }

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById('confirm-delete')?.focus()
  }

  /** A sign-in of a rename's 401 (28 V2d.5): the page keeps what it holds, and
   *  the focus goes back to the pencil. */
  function renameSignedIn(session: Session) {
    const kept = renewed(session)
    flushSync(() => setRenameAsking(false))
    if (kept) document.getElementById('server-profile-name')?.focus()
  }

  function closeRenameAsking() {
    flushSync(() => setRenameAsking(false))
    document.getElementById('server-profile-name')?.focus()
  }

  // The heading is the profile's own name (28 V2b.1): the kind's heading while
  // the read has not answered, and null (the names-failed line) when the file
  // could not be named.
  const docName =
    answer !== undefined && typeof answer === 'object' && 'doc' in answer
      ? answer.doc.name
      : undefined
  const shown =
    typeof docName === 'string' ? docName : t('server-profile-heading')
  const nameUnread = docName === null
  // A reference the names read does not give (28 V2a.4) says so as the name does.
  const namesUnread =
    nameUnread ||
    (names.names !== null &&
      answer !== undefined &&
      typeof answer === 'object' &&
      'doc' in answer &&
      answer.usedBy.some((one) => names.nameOf('instance', one) === null))
  const again = useReadAgainFocus(nameUnread, namesUnread)
  // The pencil after the heading (28 V2d.1): the name the page shows, and none
  // while the name is not read or the page is not found.
  const edit = useNameEdit({
    fieldId: 'server-profile-name',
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
    write: (trimmed) => writeName('server', id, trimmed),
    failure: (result) => profileNameFailure('server', result),
    renewals: signIns.kept,
    onSignIn: () => setRenameAsking(true),
    onSaved: (sent) => {
      void readName(true, sent)
      void names.read()
    },
  })
  if (deleted) {
    // The file is gone: the page is the one paragraph that says so, focused,
    // and the link back to the list (16 17b.8). The form went with the profile,
    // so the page asks nothing about unsaved changes any more, and no message
    // travels to the list.
    return (
      <>
        <PageHeading text={shown} />
        <p id="server-profile-deleted" tabIndex={-1}>
          {t('server-profile-deleted', shown)}
        </p>
        <p>
          <a href="#/profiles/server">{t('server-profile-back')}</a>
        </p>
      </>
    )
  }
  if (modelProfileIdUnreadable(id)) {
    return (
      <>
        <Back />
        <PageHeading text={shown} />
        <p>{t('server-profile-gone')}</p>
      </>
    )
  }
  const read =
    answer !== undefined && typeof answer === 'object' && 'doc' in answer
      ? answer
      : null
  const missing =
    answer !== undefined &&
    typeof answer === 'object' &&
    !('doc' in answer) &&
    answer.error === 'client-no-server-profile'
  // 22 D4.10: the page's Delete, the first button of the Save bar's group. A
  // profile an instance runs keeps it there, switched off, with the list's
  // reason: never hidden.
  const canDelete =
    read !== null && read.usedBy.length === 0 && read.doc.name !== null
  // A reference the names read does not give (28 V2a.4) says so as the name does.

  /** The bar's Delete pressed (22 D4.10): it opens the confirm, and is the
   *  place Cancel and Escape bring the focus back to. The Delete of a profile
   *  in use opens nothing. */
  function openDelete() {
    if (!canDelete) return
    opener.current = document.getElementById(
      'server-profile-delete',
    ) as HTMLButtonElement | null
    setConfirming(true)
  }

  /** What the bar holds under its buttons (22 D4.11): the confirm, and the
   *  paragraph a refused delete leaves. The reason the switched-off Delete
   *  cannot act is the bar's own line (22 D4.14). The bar outlives them all. */
  const pageDelete =
    read === null
      ? undefined
      : {
          id: 'server-profile-delete',
          label: t('server-profile-delete'),
          disabled: !canDelete,
          expanded: confirming,
          reason: nameUnread
            ? t('names-failed')
            : t('server-profiles-delete-in-use'),
          reasonId: nameUnread ? 'server-profile-names-status' : undefined,
          onOpen: openDelete,
          children: (
            <>
              {canDelete && confirming && (
                <ConfirmDelete
                  name={read?.doc.name ?? ''}
                  status={deleteStatus}
                  alert={deleteAlert}
                  running={deleting}
                  onConfirm={() => void doDelete()}
                  onCancel={closeConfirm}
                  onSignIn={() => setAsking(true)}
                />
              )}
              {inUse !== null && (
                <p
                  id="server-profile-in-use"
                  role="alert"
                  tabIndex={-1}
                  className="save-alert"
                >
                  {inUse}
                </p>
              )}
            </>
          ),
        }
  return (
    <>
      <Back />
      <PageHeading text={shown} actions={edit.pencil} />
      {edit.block}
      {read !== null && engines.showEngine(read.doc.engine ?? LLAMA) && (
        <p className="muted">
          {t(
            'server-profile-engine',
            engines.engineName(read.doc.engine ?? LLAMA),
          )}
        </p>
      )}
      {/* The names-failed line is always in the page, so its words land in a
          node that was already there (28 V2b.2). */}
      <p role="status" id="server-profile-names-status">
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
      {missing ? (
        // No profile by that name: the message, and nothing else (16 17a.6).
        // The paragraph is a place the focus can take: the read again after a
        // delete lands here and the group is gone (17b review D2).
        <p id="server-profile-missing" tabIndex={-1}>
          {t('server-profile-gone')}
        </p>
      ) : (
        <>
          {/* The confirm in place of the delete (16 17b.7, fe/DESIGN.md 5.2) and
              the refusal of a delete whose read again took the opener and its
              group with it (17b review D2, 22 D2.8) are the Save bar's, under
              its buttons (22 D4.11): a 409 read again names an instance, and
              the opener and its group go with it, so the bar has to outlive
              them. */}
          {read !== null && (
            <dl className="assets">
              {/* The row's label is data of the list, so it keeps the list's own
                  "Used by" (22 D2.10). */}
              <dt>{t('server-profiles-column-used-by')}</dt>
              {read.usedBy.length === 0 ? (
                <dd className="muted">{t('server-profiles-unused')}</dd>
              ) : (
                // The instance profiles that name it, each a link named by
                // its name (28 V2b.3).
                <dd>
                  {read.usedBy.map((one, n) => (
                    <Fragment key={one}>
                      {n > 0 && ', '}
                      <a href={instanceProfileHref(one)}>
                        {names.nameOf('instance', one) ?? t('name-unread')}
                      </a>
                    </Fragment>
                  ))}
                </dd>
              )}
            </dl>
          )}
          <section>
            <h2>{t('server-title')}</h2>
            <p className="intro">
              {read?.doc.engine === 'strata'
                ? t('server-profile-intro-strata')
                : t('server-profile-intro')}
            </p>
            {signIns.dropped && (
              <p role="alert" className="alert">
                {t('server-edits-dropped')}
              </p>
            )}
            <Body
              key={signIns.rereads}
              id={id}
              answer={answer}
              renewals={signIns.kept}
              renames={renames}
              pageDelete={pageDelete}
              onDirty={trackDirty}
              onReload={reload}
              onRenewed={renewed}
              nameOf={nameOf}
              onInstances={onInstances}
              devices={devices}
              devicesReading={devicesReading}
              onReadDevices={readDevicesAgain}
              ifaces={ifaces}
              ifacesReading={ifacesReading}
              onReadIfaces={readIfacesAgain}
            />
          </section>
        </>
      )}
      {renameAsking && (
        <Dialog title={t('signin-title')} onClose={closeRenameAsking}>
          <SignIn
            required={false}
            inDialog
            onSignedIn={renameSignedIn}
            onCancel={closeRenameAsking}
          />
        </Dialog>
      )}
      {/* The sign-in the confirm's alert offers (16 17b.9): the page and its
          group stay behind it. */}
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

/** The confirm in place of the delete (fe/DESIGN.md 5.2, 16 17b.7 to 17b.9):
 *  the question that names the profile, the verb and Cancel, the status line
 *  and the alert place. It is mounted while the delete is asked, so its words
 *  and its alert are its own: closing it clears all of them. */
function ConfirmDelete({
  name,
  status,
  alert,
  running,
  onConfirm,
  onCancel,
  onSignIn,
}: {
  /** The profile's name, named in the question (28 V2b.4). */
  name: string
  status: string
  alert: { text: string; signIn: boolean } | null
  /** True while the delete runs: both buttons go inactive, Escape is inert. */
  running: boolean
  onConfirm: () => void
  onCancel: () => void
  onSignIn: () => void
}) {
  const uid = useId()
  const questionId = `${uid}-question`

  // The focus moves to Cancel, the verb is one Tab away (16 17b.7).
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
      <p id={questionId}>{t('server-profile-delete-question', name)}</p>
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
      {alert !== null && <p role="alert">{alert.text}</p>}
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

/** The link back to the list, before the h1 (16 17a.5, as `model-profile-back`). */
function Back() {
  return (
    <p className="model-profile-back">
      <a href="#/profiles/server">
        <Icon name="chevron-left" />
        {t('server-profile-back')}
      </a>
    </p>
  )
}

/** The Server section's content: the form, the loading shape, or the message. */
function Body({
  id,
  answer,
  renewals,
  renames,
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
  answer: Answer | undefined
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  /** The rename reads the form has seen (28 V2d.6). */
  renames: number
  /** The page's Delete, in the bar's group (22 D4.10). */
  pageDelete?: PageDelete
  onDirty: (dirty: boolean) => void
  onReload: () => void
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
  if (answer === undefined) {
    // The shape of the page to come (16 17a.6): the Used by row, and the card
    // the form fills.
    return (
      <Loading
        text={t('server-loading')}
        shape={
          <>
            <Line />
            <CardBox />
          </>
        }
      />
    )
  }
  if (answer === 'signed-out' || answer === 'revoked') {
    return <LoadingText text={t('server-loading')} />
  }
  if ('doc' in answer) {
    // A withheld key (27d): the form would show No key, and a save would
    // erase the key, so the whole read counts as failed.
    if (withholdsKey(answer.doc)) {
      return <p>{t('server-load-failed')}</p>
    }
    return (
      <>
        {answer.doc.engineAvailable === false && (
          <p className="notice">
            <Icon name="triangle-alert" />
            {t(
              'server-profile-engine-unavailable',
              engineName(answer.doc.engine ?? LLAMA),
            )}
          </p>
        )}
        {answer.doc.engine === 'strata' ? (
          <StrataServerForm
            id={id}
            doc={answer.doc}
            renewals={renewals}
            renames={renames}
            pageDelete={pageDelete}
            onDirty={onDirty}
            onReload={onReload}
            onRenewed={onRenewed}
            nameOf={nameOf}
            onInstances={onInstances}
          />
        ) : (
          <ServerForm
            id={id}
            doc={answer.doc}
            renewals={renewals}
            renames={renames}
            runs={NO_RUNS}
            pageDelete={pageDelete}
            onDirty={onDirty}
            onReload={onReload}
            onRenewed={onRenewed}
            nameOf={nameOf}
            onInstances={onInstances}
            devices={devices}
            devicesReading={devicesReading}
            onReadDevices={onReadDevices}
            ifaces={ifaces}
            ifacesReading={ifacesReading}
            onReadIfaces={onReadIfaces}
          />
        )}
      </>
    )
  }
  return (
    <>
      <p>{errorText(answer.error)}</p>
      <ReadAgain onRead={async () => onReload()} />
    </>
  )
}

/** The message of a read error, by its key. */
function errorText(key: string): string {
  switch (key) {
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-unavailable':
      return t('api-client-unavailable')
    default:
      return t('server-load-failed')
  }
}
