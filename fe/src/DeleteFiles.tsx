// The delete's linked files, shared by the two confirms of a model profile
// (brief 48, slice CM7c, 48.22 to 48.33): the read of `GET
// /api/profiles/model/{id}/files` a confirm opens with, the fieldset it shows
// between its question and its buttons, and the reading of a delete's 200.
// The list's confirm row (RowDelete.tsx) and the page's Save bar
// (ModelProfilePage.tsx) both use this; every word is a key of the strings
// file.
import { useCallback, useEffect, useId, useState } from 'react'
import { apiError, call, type Reply } from './api.ts'
import { fileSize } from './ModelSource.tsx'
import { t } from './strings.ts'

/** One file a profile links, as `GET /api/profiles/model/{id}/files` answers
 *  it (brief 48, section 4): `shards` the count of files the entry removes,
 *  `size` their bytes together, `usedBy` the other profiles that link it, and
 *  `deletable` false outside the models folder's subfolders. */
export type LinkedFile = {
  role: string
  path: string
  shards: number
  size: number
  usedBy: string[]
  deletable: boolean
}

/** The roles in the order the `?files=` query joins them (brief 48, 48.29). */
const ROLES = ['model', 'mmproj', 'draft'] as const

/** The path's last part: the word a label and an alert name a file by. */
export function baseName(path: string): string {
  return path.split('/').pop() ?? path
}

/** What a delete with files removed (brief 48, 48.30): how many files and how
 *  many bytes between them, and the failed files' base names. */
export type DeletedFiles = {
  count: number
  bytes: number
  failed: string[]
  /** The base names of the files Strata kept, a Strata profile using them (99b.7). */
  strataKept: string[]
}

/** The 200's body of a delete that named files, read into `DeletedFiles`.
 *  Null when the body is not that shape: the plain delete answers 204. */
export function removedFiles(body: unknown): DeletedFiles | null {
  if (typeof body !== 'object' || body === null) return null
  const { removed, failed, strataKept } = body as {
    removed?: unknown
    failed?: unknown
    strataKept?: unknown
  }
  if (!Array.isArray(removed)) return null
  let bytes = 0
  for (const row of removed) {
    const size = (row as { size?: unknown } | null)?.size
    if (typeof size === 'number') bytes += size
  }
  const names = Array.isArray(failed)
    ? failed.map((row) =>
        baseName(String((row as { path?: unknown } | null)?.path ?? '')),
      )
    : []
  const kept = Array.isArray(strataKept)
    ? strataKept.map((path) => baseName(String(path)))
    : []
  return { count: removed.length, bytes, failed: names, strataKept: kept }
}

/** The read of one confirm's files: the state its answer lands in, tagged
 *  with the key of the read it answers, so a late answer of a read the
 *  confirm has closed or read again is dropped. */
type Read = {
  key: string | null
  files: LinkedFile[]
  note: 'none' | 'not-here' | 'unread' | null
}

/** The files of one confirm's delete: the read's state, the ticked roles and
 *  the handles both confirms drive it with. One confirm at a time; `id` null
 *  (its confirm closed) reads nothing. */
export type DeleteFiles = {
  /** The status line's word while the read runs, '' otherwise (48.23). */
  readStatus: string
  /** The files the read answered, in its order (48.24). */
  files: LinkedFile[]
  /** The plain line of a list with no file, a Windows node, an unread list
   *  (48.27), null when the fieldset shows. */
  note: 'none' | 'not-here' | 'unread' | null
  /** The ticked roles. */
  ticked: string[]
  /** Tick or untick one role's box. */
  toggle: (role: string) => void
  /** The `?files=` value: the ticked roles in the order model, mmproj,
   *  draft; '' when none is ticked (48.29). */
  query: () => string
  /** Read the list again: a file shared meanwhile (48.31). */
  reread: () => void
}

/** The read of `GET /api/profiles/model/{id}/files`, started while `id` names
 *  a profile: its files, or the plain line of 48.27 (no file, not on this OS,
 *  unread). The read is numbered by its key, and an answer that lands after
 *  the confirm closed or the read started again is dropped. */
export function useDeleteFiles(id: string | null): DeleteFiles {
  const [read, setRead] = useState<Read>({ key: null, files: [], note: null })
  const [ticked, setTicked] = useState<string[]>([])
  const [again, setAgain] = useState(0)
  // The confirm closed or moved to another profile: its next open reads
  // afresh, with nothing ticked (React's adjust-state-while-rendering).
  const [seen, setSeen] = useState(id)
  if (seen !== id) {
    setSeen(id)
    setRead({ key: null, files: [], note: null })
    setTicked([])
    setAgain(0)
  }
  const key = id === null ? null : `${id}#${again}`
  useEffect(() => {
    if (key === null || id === null) return
    let live = true
    void call(`/api/profiles/model/${encodeURIComponent(id)}/files`).then(
      (answer) => {
        if (!live) return
        const next = readOf(answer, key)
        setRead(next)
        // A file the read now keeps (another profile links it, or it sits
        // outside the models folder) leaves its box unticked (48.25, 48.26).
        setTicked((prev) =>
          prev.filter((role) => {
            const file = next.files.find((f) => f.role === role)
            return (
              file !== undefined && file.deletable && file.usedBy.length === 0
            )
          }),
        )
      },
      () => {
        if (live) setRead({ key, files: [], note: 'unread' })
      },
    )
    return () => {
      live = false
    }
  }, [key, id])
  const toggle = useCallback((role: string) => {
    setTicked((prev) =>
      prev.includes(role) ? prev.filter((r) => r !== role) : [...prev, role],
    )
  }, [])
  const query = useCallback(
    () => ROLES.filter((role) => ticked.includes(role)).join(','),
    [ticked],
  )
  const reread = useCallback(() => setAgain((n) => n + 1), [])
  return {
    readStatus:
      key !== null && read.key !== key ? t('delete-files-reading') : '',
    files: read.key === key ? read.files : [],
    note: read.key === key ? read.note : null,
    ticked,
    toggle,
    query,
    reread,
  }
}

/** The read's answer into the state (brief 48, 48.24, 48.27): its files in
 *  its order, else the plain line. Any other answer, 401 and 404 included, is
 *  the unread one; a 401 here asks for no sign-in, the Delete's own answer
 *  will. */
function readOf(answer: Reply, key: string): Read {
  if (answer.ok) {
    const rows = (answer.body as { files?: unknown } | null)?.files
    const files = (Array.isArray(rows) ? rows : []).filter(
      (f): f is LinkedFile =>
        typeof f === 'object' &&
        f !== null &&
        typeof (f as LinkedFile).path === 'string' &&
        ROLES.includes((f as LinkedFile).role as (typeof ROLES)[number]),
    )
    return { key, files, note: files.length === 0 ? 'none' : null }
  }
  const error = apiError(answer.body)
  if (answer.status === 422 && error?.key === 'not-on-this-os')
    return { key, files: [], note: 'not-here' }
  return { key, files: [], note: 'unread' }
}

/** True when the block shows the fieldset of the files (brief 48, 48.24):
 *  the read answered and its files are not none. The Save bar keys its own
 *  rule on it too (brief 48 designer review D3). */
export function showsFileList(files: DeleteFiles): boolean {
  return (
    files.readStatus === '' && files.note === null && files.files.length > 0
  )
}

/** The block a confirm shows between its question and its buttons (brief 48,
 *  CM7c): the fieldset of the profile's files, or the plain line of a list
 *  with no file, a Windows node or an unread list (48.27); nothing while the
 *  read runs, whose word the status line carries (48.23). */
export function DeleteFilesBlock({ files }: { files: DeleteFiles }) {
  if (files.note !== null)
    return <p className="muted">{noteText(files.note)}</p>
  if (!showsFileList(files)) return null
  return (
    <fieldset className="check-list delete-files">
      <legend>{t('delete-files-legend')}</legend>
      {files.files.map((file) => (
        <FileRow key={file.path} file={file} files={files} />
      ))}
    </fieldset>
  )
}

/** The plain line of 48.27. */
function noteText(note: 'none' | 'not-here' | 'unread'): string {
  if (note === 'none') return t('delete-files-none')
  if (note === 'not-here') return t('delete-files-not-here')
  return t('delete-files-unread')
}

/** The role's key's words with the file's name left out: the label sets the
 *  name in span.mono beside them (48.24). */
function roleWords(role: string): string {
  if (role === 'mmproj') return t('delete-file-mmproj', '')
  if (role === 'draft') return t('delete-file-draft', '')
  return t('delete-file-model', '')
}

/** One file's row: its box, its words in one span (the name in span.mono,
 *  the parts and the size after it), and a kept file's reason on its own line
 *  (48.24 to 48.26). The reason is part of the box's accessible name. */
function FileRow({ file, files }: { file: LinkedFile; files: DeleteFiles }) {
  const kept = !file.deletable || file.usedBy.length > 0
  // Two or more users: the reason says so and the names follow the label as a
  // list, the box described by it (113 RA113.1).
  const many = file.usedBy.length > 1
  const listId = `${useId()}-used-by`
  const reason =
    file.usedBy.length > 0
      ? many
        ? t('delete-file-in-use-many')
        : t('delete-file-in-use', file.usedBy.join(', '))
      : file.deletable
        ? null
        : t('delete-file-outside')
  const parts =
    file.shards > 1 ? `, ${t('model-file-parts', String(file.shards))}` : ''
  return (
    <>
      <label className="check">
        <input
          type="checkbox"
          checked={files.ticked.includes(file.role)}
          disabled={kept}
          aria-describedby={many ? listId : undefined}
          onChange={() => files.toggle(file.role)}
        />
        <span>
          {roleWords(file.role)}
          <span className="mono">{baseName(file.path)}</span>
          {parts}
          {`, ${fileSize(file.size)}`}
        </span>
        {reason !== null && <span className="muted">{reason}</span>}
      </label>
      {many && (
        <ul id={listId}>
          {file.usedBy.map((name, i) => (
            <li key={i}>{name}</li>
          ))}
        </ul>
      )}
    </>
  )
}
