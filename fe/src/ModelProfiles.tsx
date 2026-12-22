// The Model profiles page (#/profiles/model, fe/briefs/02-models.md, slice 2a,
// under the nav's Profiles group since 05b): the model profiles of every engine
// read from the bff's /api/profiles/model, with a filter over them (slice 2b),
// and its Model profile and Engine headers sorting the list (brief 17, U17c).
// Brief 22 slice IP5 (IP5.1, IP5.2, IP5.3) took the row switch and its Status
// column out: the row says which instance profiles list the model, and a row
// one lists cannot be deleted.
import {
  memo,
  useCallback,
  useDeferredValue,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
  Fragment,
} from 'react'
import { flushSync } from 'react-dom'
import { apiError, call, isRecord, sessionRevoked } from './api.ts'
import { Chip, ChipList } from './Chip.tsx'
import {
  DeleteFilesBlock,
  removedFiles,
  useDeleteFiles,
  type DeleteFiles,
} from './DeleteFiles.tsx'
import Dialog from './Dialog.tsx'
import DownloadPanel from './DownloadPanel.tsx'
import { engineEntries, engineName, type EngineEntry } from './engines.ts'
import { Icon } from './Icon.tsx'
import { type NameOf } from './Instances.tsx'
import { fileSize } from './ModelSource.tsx'
import { NewProfile } from './NewModelProfile.tsx'
import { useNames, type NamesView } from './names.ts'
import { NamesFailed, statusWithNames } from './NamesFailed.tsx'
import PageHeading from './PageHeading.tsx'
import {
  modelProfileInUse,
  modelProfileInUseReason,
} from './modelProfileDelete.ts'
import {
  ConfirmRow,
  DeleteReasons,
  RowDelete,
  useRowDelete,
} from './RowDelete.tsx'
import {
  instanceProfileHref,
  modelProfileHref,
  modelProfileIdUnreadable,
} from './route.ts'
import type { Session, SignedOut } from './session.ts'
import SignIn from './SignIn.tsx'
import { ReadAgain, focusHeading } from './ReadAgain.tsx'
import { Lines, Loading, LoadingText } from './Skeleton.tsx'
import { t } from './strings.ts'

export type ModelProfile = {
  id: string
  /** The row's own name, when the pool gives one (28 V2a.5); the store's otherwise. */
  name?: string
  engine: string
  engineAvailable: boolean
  /** The instance profiles that list this model, in their file order (IP5.0).
   *  `removable` is this list being empty. */
  usedBy?: string[]
  model: string
  /** The row's tags (31 MT3); a list that is not all strings reads as none. */
  tags?: unknown
  /** One entry per form, llama.cpp first (NB7, brief 121 MP121.1). */
  engines?: EngineEntry[]
}

/** The row's forms (NB7); the read let through only rows whose forms parse. */
function profileEngines(p: ModelProfile): EngineEntry[] {
  return engineEntries(p) ?? []
}

/** The words of one form (MP121.2): the engine's display name, with the
 *  not-available words when the node does not run it. */
function engineWords(e: EngineEntry): string {
  return e.available
    ? engineName(e.id)
    : t('model-profiles-engine-not-available', engineName(e.id))
}

/** The tags a row carries: none when the list is missing or not all strings. */
function rowTags(p: ModelProfile): string[] {
  return Array.isArray(p.tags) && p.tags.every((tag) => typeof tag === 'string')
    ? p.tags
    : []
}

/**
 * The sort of the list (brief 17 U17c): one column, ascending or descending,
 * and `null` for the file order, the order the list was read in. Only the
 * Model profile and Engine columns sort: IP5.1 took the Status column out, and
 * Used by has no order of its own to give.
 */
export type Sort = { column: Column; dir: Dir }

type Column = 'name' | 'engine'
type Dir = 'asc' | 'desc'

/**
 * The header clicked (U17c.3, U17c.4, U17c.5): a column not sorted sorts
 * ascending; ascending turns to descending; descending is the file order
 * again.
 */
function nextSort(sort: Sort | null, column: Column): Sort | null {
  if (sort === null || sort.column !== column) return { column, dir: 'asc' }
  return sort.dir === 'asc' ? { column, dir: 'desc' } : null
}

/** The words of a column, in the header and in the status line (U17c). */
function columnLabel(column: Column): string {
  return column === 'name'
    ? t('model-profiles-column-name')
    : t('model-profiles-column-engines')
}

/** The words of a sort, said on the filter's own status line (U17c). */
function sortText(sort: Sort | null): string {
  if (sort === null) return t('model-profiles-sorted-file')
  const column = columnLabel(sort.column)
  return sort.dir === 'asc'
    ? t('model-profiles-sorted-asc', column)
    : t('model-profiles-sorted-desc', column)
}

/**
 * The comparison of the brief: `localeCompare` with the base sensitivity and
 * numbers read as numbers (`Qwen3` before `Qwen3.6`), turned for descending.
 */
function compare(a: string, b: string, dir: Dir): number {
  const cmp = a.localeCompare(b, undefined, {
    sensitivity: 'base',
    numeric: true,
  })
  return dir === 'asc' ? cmp : -cmp
}

/** What the read gave: the model profiles, or the error key of its message. */
type Answer =
  | ModelProfile[]
  | { error: 'client-not-authorized' | 'client-unavailable' | 'failed' }
  | 'signed-out'
  | 'revoked'

function isModelProfile(value: unknown): value is ModelProfile {
  return (
    isRecord(value) &&
    typeof value.id === 'string' &&
    typeof value.engine === 'string' &&
    typeof value.engineAvailable === 'boolean' &&
    typeof value.model === 'string' &&
    engineEntries(value) !== null
  )
}

async function readModelProfiles(): Promise<Answer> {
  try {
    const reply = await call('/api/profiles/model')
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    if (!reply.ok) {
      const key = apiError(reply.body)?.key
      switch (key) {
        case 'client-not-authorized':
        case 'client-unavailable':
          return { error: key }
        default:
          return { error: 'failed' }
      }
    }
    if (!Array.isArray(reply.body) || !reply.body.every(isModelProfile))
      return { error: 'failed' }
    return reply.body
  } catch {
    return { error: 'failed' }
  }
}

export default function ModelProfiles({
  filterText,
  onFilterText,
  sort,
  onSort,
  nameOf,
  onSignedOut,
  onRenewed,
}: {
  /** The text kept by the shell, for the tab's life (02-models.md, 62). */
  filterText: string
  onFilterText: (text: string) => void
  /** The sort kept by the shell for the tab's life, as the filter is (U17c). */
  sort: Sort | null
  onSort: (sort: Sort | null) => void
  /** The name of an instance by its id, for the create form's download warning
   * (brief 44, DW6b). */
  nameOf: NameOf
  onSignedOut: (reason: SignedOut) => void
  onRenewed: (session: Session) => boolean
}) {
  // undefined while the reply is awaited.
  const [answer, setAnswer] = useState<Answer | undefined>(undefined)
  // Raised by a sign-in as another session: the model profiles are read again.
  const [reads, setReads] = useState(0)
  // The names of the rows (28 V2a.1): read again whenever the list is.
  const readNames = useNames().read
  // The download starts the create form signals (brief 48, CM7b): `count` on
  // every start, `confirmed` on the starts the manager answered (48.4, 48.8).
  const [downloadSignal, setDownloadSignal] = useState({
    count: 0,
    confirmed: 0,
  })

  useEffect(() => {
    let live = true
    readModelProfiles().then((a) => {
      if (!live) return
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
    return () => {
      live = false
    }
  }, [onSignedOut, reads])

  const reread = () => {
    void readNames()
    setAnswer(undefined)
    setReads((n) => n + 1)
  }

  /** The list read again with the screen left as it is: a create whose answer
   * did not arrive in time shows the new profile if the manager made one, and
   * the form the visitor typed in stays open (22 C.7). */
  const refresh = () => {
    void readNames()
    void readModelProfiles().then((a) => {
      if (a === 'signed-out' || a === 'revoked')
        onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
      else setAnswer(a)
    })
  }

  /** Read again, after a failed read (23 A9.2): the answer on screen, then the
   * focus on the h1. */
  const readAgain = async () => {
    const a = await readModelProfiles()
    void readNames()
    if (a === 'signed-out' || a === 'revoked')
      onSignedOut(a === 'revoked' ? 'revoked' : 'ended')
    else {
      flushSync(() => setAnswer(a))
      focusHeading()
    }
  }

  /** A download start the form signals (brief 48): the Download panel reads the
   * jobs on every one; a confirmed start shows the panel and takes the focus
   * (48.4), an unsure one only when the jobs read finds a job (48.8). */
  const downloadStarted = useCallback(
    () =>
      setDownloadSignal((s) => ({
        count: s.count + 1,
        confirmed: s.confirmed + 1,
      })),
    [],
  )
  const downloadUnsure = useCallback(
    () =>
      setDownloadSignal((s) => ({
        count: s.count + 1,
        confirmed: s.confirmed,
      })),
    [],
  )

  return (
    <>
      <PageHeading text={t('model-profiles-title')} />
      <section>
        <p className="intro">{t('model-profiles-intro')}</p>
        <Body
          answer={answer}
          filter={filterText}
          onFilter={onFilterText}
          sort={sort}
          onSort={onSort}
          onRenewed={onRenewed}
          onReread={reread}
          onReadAgain={readAgain}
          downloadSignal={downloadSignal}
        />
        {Array.isArray(answer) && (
          <NewProfile
            rows={answer}
            nameOf={nameOf}
            onRenewed={onRenewed}
            onRefresh={refresh}
            onDownloadStarted={downloadStarted}
            onDownloadUnsure={downloadUnsure}
          />
        )}
      </section>
    </>
  )
}

/** The model profiles as a table, or the message in their place. */
function Body({
  answer,
  filter,
  onFilter,
  sort,
  onSort,
  onRenewed,
  onReread,
  onReadAgain,
  downloadSignal,
}: {
  answer: Answer | undefined
  filter: string
  onFilter: (text: string) => void
  sort: Sort | null
  onSort: (sort: Sort | null) => void
  onRenewed: (session: Session) => boolean
  onReread: () => void
  onReadAgain: () => Promise<void>
  downloadSignal: { count: number; confirmed: number }
}) {
  // The first names read is awaited with the rows (28 V2a.3).
  const names = useNames()
  if (answer === undefined || names.names === null) {
    // The rows' skeleton (17a.4): three lines in the table's place.
    return (
      <Loading text={t('model-profiles-loading')} shape={<Lines n={3} />} />
    )
  }
  if (answer === 'signed-out' || answer === 'revoked') {
    return <LoadingText text={t('model-profiles-loading')} />
  }
  if (!Array.isArray(answer)) {
    return (
      <>
        <p>
          {answer.error === 'client-not-authorized'
            ? t('api-client-not-authorized')
            : answer.error === 'client-unavailable'
              ? t('api-client-unavailable')
              : t('model-profiles-load-failed')}
        </p>
        <ReadAgain onRead={onReadAgain} />
      </>
    )
  }
  if (answer.length === 0) {
    return <p>{t('model-profiles-empty')}</p>
  }
  return (
    <Filtered
      read={answer}
      filter={filter}
      onFilter={onFilter}
      sort={sort}
      onSort={onSort}
      onRenewed={onRenewed}
      onReread={onReread}
      downloadSignal={downloadSignal}
    />
  )
}

/** The GUI's rule: the whole text, lowercased, in the name or the model; and
 * (23 A3.2) in the name of an instance profile that lists the row (28 V2a.6);
 * and (31 B.3) in one tag of the row, so `coding, fast` matches no row. */
function matches(
  p: ModelProfile,
  filter: string,
  nameOf: NamesView['nameOf'],
): boolean {
  const text = filter.toLowerCase()
  return (
    (p.name ?? nameOf('model', p.id) ?? '').toLowerCase().includes(text) ||
    p.model.toLowerCase().includes(text) ||
    rowTags(p).some((tag) => tag.toLowerCase().includes(text)) ||
    (p.usedBy ?? []).some((id) =>
      (nameOf('instance', id) ?? '').toLowerCase().includes(text),
    )
  )
}

/**
 * The filter field, its status line, and the rows the filter lets through and
 * the sort orders (2c, U17c). The text and the sort are the shell's (62), never
 * this component's: they outlive the page. The rows read the deferred text, so
 * typing stays smooth on a long list (U17c: `useDeferredValue`); the field
 * itself shows what is typed.
 */
function Filtered({
  read,
  filter,
  onFilter,
  sort,
  onSort,
  onRenewed,
  onReread,
  downloadSignal,
}: {
  read: ModelProfile[]
  filter: string
  onFilter: (text: string) => void
  sort: Sort | null
  onSort: (sort: Sort | null) => void
  onRenewed: (session: Session) => boolean
  onReread: () => void
  downloadSignal: { count: number; confirmed: number }
}) {
  const uid = useId()
  // The rows as read; a delete takes one out in place (22 D4.6).
  const [rows, setRows] = useState(read)
  const [status, setStatus] = useState('')
  // What the last header click sorted, said on the filter's status line until
  // the field is typed again (U17c).
  const [announced, setAnnounced] = useState('')
  const [alert, setAlert] = useState<{ text: string; signIn: boolean } | null>(
    null,
  )
  const [asking, setAsking] = useState(false)
  const field = useRef<HTMLInputElement>(null)
  const deferred = useDeferredValue(filter)
  const names = useNames()
  /** A row's name by its id: its own, else the store's (28 V2a.5). */
  const nameFor = (id: string) =>
    rows.find((p) => p.id === id)?.name ?? names.nameOf('model', id)
  // The rows the filter lets through, in the sort's order: the file order is
  // the order they were read in, so a tie keeps it (U17c.5).
  const shown = useMemo(() => {
    const listed = rows
      .map((p, i) => ({ p, i }))
      .filter(({ p }) => matches(p, deferred, names.nameOf))
    if (sort === null) return listed
    const key = (p: ModelProfile) =>
      sort.column === 'name'
        ? (p.name ?? names.nameOf('model', p.id) ?? '')
        : profileEngines(p).map(engineWords).join(', ')
    return listed.sort(
      (a, b) => compare(key(a.p), key(b.p), sort.dir) || a.i - b.i,
    )
  }, [rows, deferred, sort, names])
  /** A name the read did not give (28 V2a.4): the row's own, or an instance's. */
  const unread = rows.some(
    (p) =>
      (p.name ?? names.nameOf('model', p.id)) === null ||
      (p.usedBy ?? []).some((id) => names.nameOf('instance', id) === null),
  )
  // The header clicked: the shell keeps the new sort, the status line says it.
  const sortBy = useCallback(
    (column: Column) => {
      const next = nextSort(sort, column)
      setAnnounced(sortText(next))
      onSort(next)
    },
    [sort, onSort],
  )

  /** The 200 of a delete that named files (brief 48, 48.30): the done line's
   *  words (null: the plain deleted line) and the failed files' alert. */
  function deletedWithFiles(
    body: unknown,
    name: string,
  ): { status: string | null; alert: string | null } {
    const removed = removedFiles(body)
    if (removed === null) return { status: null, alert: null }
    return {
      status:
        removed.count > 0
          ? t(
              'model-profile-deleted-with-files',
              name,
              String(removed.count),
              fileSize(removed.bytes),
            )
          : null,
      alert:
        removed.failed.length > 0
          ? t('delete-files-failed', removed.failed.join(', '))
          : null,
    }
  }

  // CM7c (brief 48): the confirm row's files block. The delete's host is
  // built before the read's hook, which names the profile the confirm is open
  // for, so the host reaches the read through this ref.
  const filesRef = useRef<DeleteFiles | null>(null)

  /** The row delete (22 D4): the − of a row, its confirm row, and the answers.
   *  The list is read again in place, never through the skeleton, so the words
   *  of a refusal outlive the read that brings them (22 D4.7). */
  const del = useRowDelete({
    path: (id) => `/api/profiles/model/${encodeURIComponent(id)}`,
    deleted: (id) =>
      t('model-profiles-deleted', nameFor(id) ?? t('name-unread')),
    remove: (id) => setRows((ps) => ps.filter((p) => p.id !== id)),
    reread: async () => {
      const again = await readModelProfiles()
      if (!Array.isArray(again)) return null
      setRows(again)
      return again.map((p) => p.id)
    },
    order: shown.map(({ p }) => p.id),
    minus: (id) => document.getElementById(`${uid}-delete-${id}`),
    // The list has no control of its own after the rows: with no row left the
    // focus stays where the browser puts it.
    lastResort: () => null,
    onStatus: setStatus,
    onAlert: setAlert,
    onSignIn: () => setAsking(true),
    files: {
      query: () => filesRef.current?.query() ?? '',
      answer: (body, id) =>
        deletedWithFiles(body, nameFor(id) ?? t('name-unread')),
      shared: () => filesRef.current?.reread(),
    },
  })
  const files = useDeleteFiles(del.confirming)
  useEffect(() => {
    filesRef.current = files
  }, [files])

  function closeAsking() {
    flushSync(() => setAsking(false))
    document.getElementById(`${uid}-sign-in`)?.focus()
  }

  // The group's Sign in (22 D4.7): the same dialog the alert opens.
  const askSignIn = useCallback(() => setAsking(true), [])

  /** The rows and the names read again in place, for a download's done
   *  (brief 48, 48.17): the list keeps its place and the Download panel with
   *  it, never the skeleton. */
  const readNames = names.read
  const rereadRows = useCallback(() => {
    void readNames()
    void readModelProfiles().then((a) => {
      if (Array.isArray(a)) setRows(a)
    })
  }, [readNames])

  /** A sign-in in the dialog: the list keeps its rows, the words of the refusal
   *  go with the dialog, and the focus returns to the Sign in (22 D4.7). */
  function signedIn(session: Session) {
    const kept = onRenewed(session)
    flushSync(() => {
      setAsking(false)
      setAlert(null)
    })
    if (kept) document.getElementById(`${uid}-sign-in`)?.focus()
    else onReread()
  }

  /** The field typed: the count of the rows replaces the sort's word (U17c). */
  function typed(text: string) {
    setAnnounced('')
    onFilter(text)
  }

  function clear() {
    typed('')
    field.current?.focus()
  }

  // The status line: the sort that was just made, ahead of the count of the
  // rows the filter lets through (U17c: typing clears the sort's words, so a
  // later filter change leaves the count as it was before the headers).
  const count =
    filter === ''
      ? ''
      : shown.length === 0
        ? t('model-profiles-no-match')
        : t(
            'model-profiles-filter-count',
            String(shown.length),
            String(rows.length),
          )
  const statusText = [announced, count].filter((s) => s !== '').join(' ')

  return (
    <>
      {/* The Download panel (brief 48, CM7b): after the intro, before the
          filter. */}
      <DownloadPanel
        signal={downloadSignal}
        onRenewed={onRenewed}
        onReread={onReread}
        onStatus={setStatus}
        rereadRows={rereadRows}
      />
      <div className="model-profiles-filter">
        <label htmlFor="model-profiles-filter">
          {t('model-profiles-filter-label')}
        </label>
        <div className="model-profiles-filter-row">
          <Icon name="search" />
          <input
            ref={field}
            id="model-profiles-filter"
            type="search"
            autoComplete="off"
            spellCheck={false}
            aria-describedby="model-profiles-filter-hint"
            value={filter}
            onChange={(e) => typed(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === 'Escape' && filter !== '') {
                e.preventDefault()
                typed('')
              }
            }}
          />
          {filter !== '' && (
            <button type="button" className="secondary" onClick={clear}>
              {t('model-profiles-filter-clear')}
            </button>
          )}
        </div>
        <p
          id="model-profiles-filter-hint"
          className="model-profiles-filter-hint"
        >
          {t('model-profiles-filter-hint')}
        </p>
      </div>
      <p role="status" className="model-profiles-filter-status">
        {statusText}
      </p>
      {/* IP5.1: the switch's region, its alert and the restart offer of 17d.5b
          go with the row switch. The row delete's words (22 D4.7) keep a line
          above the table, as on the Server profiles list. */}
      <p role="status" className="save-status">
        {statusWithNames(status, unread, names.reading)}
      </p>
      {alert !== null && <p role="alert">{alert.text}</p>}
      {alert?.signIn && (
        <button
          id={`${uid}-sign-in`}
          type="button"
          className="secondary"
          onClick={() => setAsking(true)}
        >
          {t('session-sign-in')}
        </button>
      )}
      <NamesFailed unread={unread} />
      {shown.length > 0 && (
        <Table
          uid={uid}
          rows={shown}
          deleting={del.deleting}
          confirming={del.confirming}
          deleteFiles={files}
          sort={sort}
          onSort={sortBy}
          onDelete={del.open}
          onConfirm={del.confirm}
          onCancel={del.close}
          onSignIn={askSignIn}
          confirmStatus={del.status || files.readStatus}
          confirmAlert={del.alert}
        />
      )}
      {/* The reasons the disabled − describe (22 D4.2): out of the cells, and
          after the table, so the list's lines are all that stands above it. A
          row an instance profile lists cannot be deleted (IP5.3). */}
      <DeleteReasons
        items={shown
          .filter(
            ({ p }) =>
              (p.name ?? names.nameOf('model', p.id)) === null ||
              (p.usedBy ?? []).length > 0,
          )
          .map(({ p }) => ({
            id: `${uid}-delete-${p.id}`,
            // A name the read did not give wins over the use (28 V2a.4).
            reason:
              (p.name ?? names.nameOf('model', p.id)) === null
                ? t('names-failed')
                : t('model-profiles-delete-in-use'),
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

/**
 * The model profiles as a table; row `i` (its place in the list read) names its
 * switch `<uid>-switch-<i>` by its name `<uid>-name-<i>`. The table is the only
 * child of the scroll box of 10 R1.3: the box is generic (no role, no name, no
 * tabindex), every row holding a focusable control, so Tab reaches each column
 * and scrolls the box to what it focuses.
 *
 * The Model profile and Engine headers are buttons that sort the list (brief 17
 * U17c, the APG's sortable table): the sorted column's `th` carries `aria-sort`
 * and its arrow points one way, the others carry none and point both ways. The
 * rows are memoised so a keystroke in the filter, whose deferred value lands in
 * a later render, redraws them once.
 */
const Table = memo(function Table({
  uid,
  rows,
  deleting,
  confirming,
  deleteFiles,
  sort,
  onSort,
  onDelete,
  onConfirm,
  onCancel,
  onSignIn,
  confirmStatus,
  confirmAlert,
}: {
  uid: string
  rows: { p: ModelProfile; i: number }[]
  /** A delete runs: every row's − is aria-disabled (22 D4.5). */
  deleting: boolean
  /** The row whose confirm row is open, null when none is (22 D4.4). */
  confirming: string | null
  /** The open confirm's files block (brief 48, CM7c). */
  deleteFiles: DeleteFiles
  sort: Sort | null
  onSort: (column: Column) => void
  onDelete: (id: string) => void
  onConfirm: () => void
  onCancel: () => void
  onSignIn: () => void
  confirmStatus: string
  confirmAlert: { text: string; signIn: boolean } | null
}) {
  /** One sortable header cell: the column's text in a button, its arrow. */
  const header = (column: Column, label: string, id?: string) => {
    const dir = sort !== null && sort.column === column ? sort.dir : null
    return (
      <th
        id={id}
        scope="col"
        aria-sort={
          dir === null ? undefined : dir === 'asc' ? 'ascending' : 'descending'
        }
      >
        <button type="button" onClick={() => onSort(column)}>
          {label}
          <Icon
            name={
              dir === null
                ? 'arrow-up-down'
                : dir === 'asc'
                  ? 'arrow-up'
                  : 'arrow-down'
            }
          />
        </button>
      </th>
    )
  }
  const names = useNames()
  return (
    <div className="table-scroll">
      <table className="model-profiles" aria-labelledby="page-heading">
        <thead>
          <tr>
            {header('name', columnLabel('name'))}
            {header('engine', columnLabel('engine'), `${uid}-engines`)}
            <th scope="col">{t('model-profiles-column-used-by')}</th>
            {/* The column of the row's actions (22 D4.23): its word is for a
                reader, so the column is announced; the eye sees no heading over
                an icon. */}
            <th scope="col">
              <span className="visually-hidden">
                {t('profiles-column-actions')}
              </span>
            </th>
          </tr>
        </thead>
        <tbody>
          {rows.map(({ p, i }) => {
            // The forms as fixed chips (MP121.2), named by the Engines header;
            // a profile with none says so, muted. The name cell carries the same
            // words as muted text under the name (22 D4.35, MP121.3): the sheet
            // hides the Engines column below 480 px, where the line is what
            // says what runs the profile. It stands beside the span that names the row's
            // link and delete (2d.60, the designer's ruling of 2026-11-27).
            const forms = profileEngines(p)
            const chips =
              forms.length === 0 ? null : (
                <ChipList labelledBy={`${uid}-engines`}>
                  {forms.map((e) => (
                    <Chip
                      key={e.id}
                      tag={engineWords(e)}
                      muted={!e.available}
                    />
                  ))}
                </ChipList>
              )
            // The instance profiles that list this model (IP5.2): each is a
            // link named by its id alone, the D4.37 rule.
            const usedBy = p.usedBy ?? []
            const name = p.name ?? names.nameOf('model', p.id)
            return (
              <Fragment key={p.id}>
                <tr>
                  <td>
                    <span id={`${uid}-name-${i}`}>
                      {modelProfileIdUnreadable(p.id) ? (
                        (name ?? t('name-unread'))
                      ) : (
                        <a href={modelProfileHref(p.id)}>
                          {name ?? t('name-unread')}
                        </a>
                      )}
                    </span>
                    <span className="muted">
                      {forms.length === 0
                        ? t('model-profiles-no-engine')
                        : forms.map(engineWords).join(', ')}
                    </span>
                    {rowTags(p).length > 0 && (
                      <span className="profile-tags">
                        <span className="visually-hidden">
                          {t('model-profiles-tags')}{' '}
                        </span>
                        {rowTags(p).join(', ')}
                      </span>
                    )}
                  </td>
                  <td>
                    {chips ?? (
                      <span className="muted">
                        {t('model-profiles-no-engine')}
                      </span>
                    )}
                  </td>
                  <td>
                    {usedBy.length === 0 ? (
                      <span className="muted">
                        {t('model-profiles-unused')}
                      </span>
                    ) : (
                      usedBy.map((id, n) => (
                        <Fragment key={id}>
                          {n > 0 && ', '}
                          <a href={instanceProfileHref(id)}>
                            {names.nameOf('instance', id) ?? t('name-unread')}
                          </a>
                        </Fragment>
                      ))
                    )}
                  </td>
                  {/* The row's actions (22 D4.23): the trash can alone, in the
                    column every row ends with. */}
                  <td>
                    <RowDelete
                      domId={`${uid}-delete-${p.id}`}
                      name={t(
                        'model-profiles-delete-row',
                        name ?? t('name-unread'),
                      )}
                      reason={
                        name === null
                          ? t('names-failed')
                          : modelProfileInUseReason(p.usedBy)
                      }
                      disabled={name === null || modelProfileInUse(p.usedBy)}
                      busy={deleting}
                      open={confirming === p.id}
                      onPress={() => onDelete(p.id)}
                    />
                  </td>
                </tr>
                {confirming === p.id && (
                  <ConfirmRow
                    columns={4}
                    question={
                      forms.length >= 2
                        ? t(
                            'model-profiles-delete-question-both',
                            name ?? t('name-unread'),
                          )
                        : t(
                            'model-profiles-delete-question',
                            name ?? t('name-unread'),
                          )
                    }
                    files={<DeleteFilesBlock files={deleteFiles} />}
                    status={confirmStatus}
                    alert={confirmAlert}
                    running={deleting}
                    onConfirm={onConfirm}
                    onCancel={onCancel}
                    onSignIn={onSignIn}
                  />
                )}
              </Fragment>
            )
          })}
        </tbody>
      </table>
    </div>
  )
})
