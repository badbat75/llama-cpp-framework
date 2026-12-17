// The model source picker (fe/briefs/22-model-sources.md, 22P and 22E.0): the
// file combobox over the models folder, the Hugging Face repo field with Show
// quants, and the quant radios, as one piece two places use: the New model
// profile form (22C) and the model profile page's Assets card (22E). The hook
// owns what the picker holds and reads (the folder, the listing, the pick); the
// host owns the choice between sources, the errors, the status line and the
// alert, and what the value means. Every text is in strings/en_US.json.
import {
  useCallback,
  type Dispatch,
  type SetStateAction,
  useEffect,
  useMemo,
  useRef,
  useContext,
  useState,
  type KeyboardEvent,
  type ReactNode,
} from 'react'
import { flushSync } from 'react-dom'
import {
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import {
  ElsewhereLine,
  FieldError,
  Hint,
  type ElsewhereProp,
  FieldsOff,
} from './Field.tsx'
import { refusalOf, type RefusalTable } from './refusal.ts'
import { FileBrowse } from './BrowseFiles.tsx'
import { HfSearch } from './HfSearch.tsx'
import { t } from './strings.ts'

/**
 * One row of `GET /api/node/model-files` (fe/briefs/api-contract.md 226): the
 * full path of the manager's walk, its bytes, the shard count of a split model
 * and the first subfolder it sits in.
 */
export type ModelFile = {
  path: string
  size: number
  shards: number
  category: string | null
}

/** The folder read the file picker works with, and why it gave nothing. */
export type Folder =
  | { state: 'loading' }
  | { state: 'ready'; dir: string; rows: ModelFile[]; truncated: boolean }
  | { state: 'empty'; dir: string }
  | { state: 'unreadable'; arg: string }
  | { state: 'failed' }
  | { state: 'session' }

function isModelFile(value: unknown): value is ModelFile {
  return (
    isRecord(value) &&
    typeof value.path === 'string' &&
    typeof value.size === 'number' &&
    typeof value.shards === 'number'
  )
}

/** A file's own name, the place 22 P.5a's six words are looked for: the part
 * after the last `/` or `\`. */
export function fileBaseName(path: string): string {
  const at = Math.max(path.lastIndexOf('/'), path.lastIndexOf('\\'))
  return path.slice(at + 1)
}

/** The files no picker offers: a projector, an imatrix and a draft's file,
 * named as llama.cpp names them (22 P.5a, `NOT_A_MODEL` in
 * `crates/core/src/hf.rs`): the file's own name, letter case kept. */
export const NOT_A_MODEL = /mmproj|imatrix|mtp-|eagle3-|dflash-|dspark-/

/** What a model file field picks (fe/briefs/38-file-pickers.md): the field
 * decides which names its list and its Browse dialog offer. `table` is the
 * `ple` field of brief 103: every `.gguf` of the folder, no name rule. */
export type FileKind = 'model' | 'mmproj' | 'draft' | 'table'

/** The drafter markers of brief 46 (19e-A), in the order `drafter_kind` in
 * `crates/core/src/hf.rs` tries them; a name with two is the first of them. */
const DRAFTER_MARKERS = ['mtp-', 'dflash-', 'dspark-', 'eagle3-'] as const

/** The drafter kind a file's own name carries (brief 46, 46.1), or null: the
 * marker it holds in the order above, letter case kept, so `MTP-` is no
 * marker. */
export function drafterKindOf(name: string): string | null {
  for (const marker of DRAFTER_MARKERS)
    if (name.includes(marker)) return marker.slice(0, -1)
  return null
}

/** Whether the kind's name rule offers a file (38 decision 2): the projector
 * names hold `mmproj`, the model is the model kind's rule, and the draft
 * offers the drafters only (brief 46, 46.1). */
export function offersName(kind: FileKind, name: string): boolean {
  if (kind === 'mmproj') return name.includes('mmproj')
  if (kind === 'draft') return drafterKindOf(name) !== null
  if (kind === 'table') return true
  return !NOT_A_MODEL.test(name)
}

/** The path as the folder's own `dir` spells it, what the typed text filters
 * (22 P.5a). A path outside `dir` is kept whole. */
export function fileRelative(path: string, dir: string): string {
  return path.startsWith(`${dir}/`) ? path.slice(dir.length + 1) : path
}

/** The bytes as one option reads them: GiB with one decimal, MiB with none
 * below 0.1 GiB (brief 22, section 2). */
export function fileSize(bytes: number): string {
  const gib = bytes / 2 ** 30
  return gib < 0.1
    ? `${Math.round(bytes / 2 ** 20)} MiB`
    : `${gib.toFixed(1)} GiB`
}

/** What one option reads: the path under `dir`, the size, and the shard count
 * of a split model (22 P.5). */
function fileOption(row: ModelFile, dir: string): string {
  const parts =
    row.shards > 1 ? `, ${t('model-file-parts', String(row.shards))}` : ''
  return `${fileRelative(row.path, dir)}, ${fileSize(row.size)}${parts}`
}

/** The options the list shows at most (22 P.5). */
const OPTION_MAX = 50

/** What one Hugging Face quant gives the create: the repo with the quant's tag,
 * and the file inside the repo when the row names one
 * (fe/briefs/api-contract.md 740). */
export type HfValue = { 'hf-repo': string; 'hf-file'?: string }

/** One row of `GET /api/hf/files` (fe/briefs/api-contract.md 736): one
 * quantization of the repo, its bytes, its shard count, whether llama.cpp calls
 * it the default, and the pair the create sends. */
export type HfFile = {
  tag: string
  /** The file the quant's first shard is (40 F.9: a draft's row names it). */
  file?: string
  /** The projector the repo carries beside the quant, and the drafter llama.cpp
   * would pair with it, when the reply says. */
  sidecars?: {
    mmproj?: string | null
    drafter?: { kind: string; file: string } | null
  }
  shards: number
  size: number
  default: boolean
  value: HfValue
}

function isHfValue(value: unknown): value is HfValue {
  return (
    isRecord(value) &&
    typeof value['hf-repo'] === 'string' &&
    (value['hf-file'] === undefined || typeof value['hf-file'] === 'string')
  )
}

export function isHfFile(value: unknown): value is HfFile {
  return (
    isRecord(value) &&
    typeof value.tag === 'string' &&
    typeof value.shards === 'number' &&
    typeof value.size === 'number' &&
    typeof value.default === 'boolean' &&
    isHfValue(value.value)
  )
}

/** The repo id as the bff's `valid_repo_id` judges it (22 P.8,
 * `crates/core/src/hf.rs`): two segments of ASCII letters, digits and `_`, each
 * of them run together by a single `.`, `-` or `_`, one `/` between the two,
 * the whole at most 256 characters. */
const REPO_ID =
  /^[A-Za-z0-9_]+([._-][A-Za-z0-9_]+)*\/[A-Za-z0-9_]+([._-][A-Za-z0-9_]+)*$/

/** The repo the field's text gives (22 P.8): a huggingface.co,
 * www.huggingface.co or hf.co address first reduced to its first two path
 * segments, then a `:TAG` end set apart. `null` for text that is no repo id. */
export function repoOf(text: string): { repo: string; tag: string } | null {
  let s = text.trim()
  const host = /^(?:https?:\/\/)?(?:www\.)?(?:huggingface|hf)\.co\/(.+)$/i.exec(
    s,
  )
  if (host !== null)
    s = host[1]!
      .split('/')
      .filter((p) => p !== '')
      .slice(0, 2)
      .join('/')
  const at = s.lastIndexOf(':')
  const tag = at < 0 ? '' : s.slice(at + 1)
  if (at >= 0) s = s.slice(0, at)
  return s.length <= 256 && REPO_ID.test(s) ? { repo: s, tag } : null
}

/** What one quant reads (22 P.9): its tag, the size, the shard count of a model
 * split in parts, and llama.cpp's own mark on the default one. */
export function quantLabel(row: HfFile): string {
  const parts =
    row.shards > 1 ? `, ${t('model-file-parts', String(row.shards))}` : ''
  const mark = row.default ? `, ${t('hf-quant-default')}` : ''
  return `${row.tag}, ${fileSize(row.size)}${parts}${mark}`
}

/** The listing's refusals (22 P.10, P.10a), each with the words of its own key,
 * one literal t() call per key. The bff's 400 `hf-repo-invalid` is the same rule
 * as the page's own check, so it goes under the field as that does; every other
 * refusal is the alert's, and a key the table does not know is `request-failed`.
 * The focus stays on Show quants for all of them. */
export const HF_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'hf-repo-invalid':
        return t('api-hf-repo-invalid')
      case 'hf-repo-unavailable':
        return t('api-hf-repo-unavailable', ...args)
      case 'hf-repo-moved':
        return t('api-hf-repo-moved', ...args)
      case 'hf-unreachable':
        return t('api-hf-unreachable')
      case 'hf-bad-answer':
        return t('api-hf-bad-answer')
      case 'hf-tool-missing':
        return t('api-hf-tool-missing')
      case 'hf-busy':
        return t('api-hf-busy')
      default:
        return undefined
    }
  },
  field: (key) => (key === 'hf-repo-invalid' ? 'hf' : undefined),
}

/** The repo's page on Hugging Face, each part percent-encoded (33 E3.2). */
export function hfRepoHref(repo: string): string {
  return `https://huggingface.co/${repo.split('/').map(encodeURIComponent).join('/')}`
}

/** The ids of the picker's controls, as the host gives them. */
export type SourceIds = {
  file: string
  list: string
  hf: string
  show: string
  quant: string
}

/** What the picker asks of its host. */
export type SourceHost = {
  /** Sets or clears the text under the file field (`model`) or the repo field
   * (`hf`). */
  setError: (key: 'model' | 'hf', text: string | undefined) => void
  setStatus: (text: string) => void
  setAlert: (alert: { text: string; signIn: boolean } | null) => void
  /** A read answered 401: the sign-in that follows gives the focus back to
   * `to`. */
  onSession: (to: 'folder' | 'quants') => void
  openSignIn: () => void
  /** The visitor changed the file field, or the repo field with its quants. */
  onEdit?: (which: 'file' | 'hf') => void
  /** The folder read landed. */
  onFolder?: (folder: Folder) => void
  /** A Show quants listing landed for `repo` (the repo id, tag dropped): the
   * page keeps its projectors and drafters (40 F.2, one read for both pickers). */
  onListing?: (repo: string, body: Record<string, unknown>) => void
  /** The `hf-file` the quants' pick should land on first, when the host has one
   * saved (22 E.2). */
  preferFile?: () => string | undefined
}

/** What a projector or draft field takes from the main model's picker: its
 * folder read. */
export type FolderOwner = {
  folder: Folder
  setFolder: Dispatch<SetStateAction<Folder>>
  canRetry: boolean
  setCanRetry: Dispatch<SetStateAction<boolean>>
  readFolder: () => Promise<Folder>
  ensureFolder: () => void
}

/** The picker's state and what it does. `enabled` is whether the file field is
 * shown: the folder is read once, the first time it is. */
export function useModelSource(
  ids: SourceIds,
  host: SourceHost,
  enabled: boolean,
  init: { text?: string; hfText?: string } = {},
  opts: { kind?: FileKind; parent?: FolderOwner } = {},
) {
  const kind = opts.kind ?? 'model'
  // A projector or a draft field reads the folder through the main model's
  // picker (`parent`): one read for the three fields.
  const parent = opts.parent
  const [text, setText] = useState(init.text ?? '')
  const [picked, setPicked] = useState('')
  const [ownFolder, setOwnFolder] = useState<Folder>({ state: 'loading' })
  // The Hugging Face choice (22 P.7 to P.9): the field's text, the quants the
  // last listing gave with the one checked and the value it gives, and the read
  // in flight. The read is the field's own, started by Show quants.
  const [hfText, setHfText] = useState(init.hfText ?? '')
  const [quants, setQuants] = useState<HfFile[] | null>(null)
  const [quantAt, setQuantAt] = useState<number | null>(null)
  const [hfPick, setHfPick] = useState<HfValue | null>(null)
  const [reading, setReading] = useState(false)
  // The repo a refusal `hf-repo-unavailable` named: its gated line shows until
  // the next press, an edit, a reset or a switch of source (33 E3.2, E3.3).
  const [gated, setGated] = useState<string | null>(null)
  const readingRef = useRef(false)
  // The listing in flight is the latest one asked: an edit of the repo field, a
  // reset, a switch of the source and a new Show quants each make the answer of
  // an earlier read stale, and a stale answer touches nothing.
  const listing = useRef(0)
  // The retry stays mounted while the read it started is open, so its focus
  // survives the retry (22 P.6).
  const [ownCanRetry, setOwnCanRetry] = useState(false)
  const folder = parent?.folder ?? ownFolder
  const setFolder = parent?.setFolder ?? setOwnFolder
  const canRetry = parent?.canRetry ?? ownCanRetry
  const setCanRetry = parent?.setCanRetry ?? setOwnCanRetry
  // The list starts closed and stays closed when the folder's rows land: the
  // state line announces them. Down, an edit or a click in the box opens it,
  // Escape, a pick or the focus leaving closes it (22 P.3, 22 P.4).
  const [listOpen, setListOpen] = useState(false)
  const [active, setActive] = useState<number | null>(null)

  /** The folder read answers the folder's state from the manager's reply, and
   * writes nothing: whoever starts the read writes the line it shows while it
   * is open (22 P.4, 22 P.6). */
  const readFiles = useCallback(async (): Promise<Folder> => {
    let answer: Reply | undefined
    try {
      answer = await call('/api/node/model-files')
    } catch {
      answer = undefined
    }
    const reply = answer
    if (reply === undefined) return { state: 'failed' }
    if (sessionEnded(reply)) return { state: 'session' }
    const body = reply.body
    if (
      !reply.ok ||
      !isRecord(body) ||
      !Array.isArray(body.files) ||
      !body.files.every(isModelFile)
    ) {
      // A read that did not answer with the folder says so and offers the
      // retry: the manager being down is one of them (22 P.6).
      return { state: 'failed' }
    }
    const dir = typeof body.dir === 'string' ? body.dir : ''
    if (isRecord(body.error) && typeof body.error.key === 'string') {
      const args = Array.isArray(body.error.args) ? body.error.args : []
      return {
        state: 'unreadable',
        arg: typeof args[0] === 'string' ? args[0] : dir,
      }
    }
    const files = body.files as ModelFile[]
    if (files.length === 0) return { state: 'empty', dir }
    return {
      state: 'ready',
      dir,
      rows: files,
      truncated: body.truncated === true,
    }
  }, [])

  // The showing of the file field reads the folder once (22 P.4): switching the
  // picker hides the field, it never unmounts, so nothing is read again.
  const started = useRef(false)
  /** The first read of the folder, whichever of the three fields asks. */
  function ensureFolder() {
    if (started.current) return
    started.current = true
    void readFiles().then((next) => {
      setFolder(next)
      setCanRetry(next.state !== 'ready' && next.state !== 'session')
      host.onFolder?.(next)
    })
  }
  useEffect(() => {
    if (!enabled) return
    ;(parent?.ensureFolder ?? ensureFolder)()
    // The host's callbacks are read as they stand when the folder lands.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [enabled, readFiles])

  /** A read the visitor starts: the retry (22 P.6), and the sign-in on the
   * folder's line. The retry stays offered while it runs, so its focus
   * survives. */
  async function readFolder(): Promise<Folder> {
    if (parent !== undefined) return parent.readFolder()
    const next = await readFiles()
    setFolder(next)
    setCanRetry(next.state !== 'ready' && next.state !== 'session')
    host.onFolder?.(next)
    return next
  }

  /** The rows the list shows: the folder's main models, narrowed by the typed
   * text. Text equal to a picked path keeps the list whole with that row marked
   * picked, so the visitor sees what is picked (22 P.3, 22 P.5a). */
  const shown = useMemo(() => {
    if (folder.state !== 'ready') return []
    const keep = folder.rows.filter((r) =>
      offersName(kind, fileBaseName(r.path)),
    )
    if (picked !== '' && keep.some((r) => r.path === picked)) return keep
    const q = text.trim().toLowerCase()
    if (q === '') return keep
    return keep.filter((r) =>
      fileRelative(r.path, folder.dir).toLowerCase().includes(q),
    )
  }, [folder, text, picked, kind])

  const expanded = listOpen && shown.length > 0
  const activeAt =
    expanded && active !== null ? Math.min(active, shown.length - 1) : null
  const dir = folder.state === 'ready' ? folder.dir : ''

  /** The folder's one state line (22 P.6): one text at a time, the walk's own
   * truncation said after the count. */
  const folderText = folderTextOf(folder, shown.length, kind)

  /** A pick writes the row's whole path and closes the list (22 P.3). */
  function pick(row: ModelFile) {
    setText(row.path)
    setPicked(row.path)
    setListOpen(false)
    setActive(null)
    host.setError('model', undefined)
    host.onEdit?.('file')
    // The projector's and the draft's fields say what a pick picked, as the
    // Browse dialog's Choose does (38 F.9).
    if (kind !== 'model')
      host.setStatus(t('file-picked', fileBaseName(row.path)))
  }

  /** The Browse dialog's Choose (38 B.6): the file is picked as a click on an
   * option picks it, and the field's status line says so. */
  function choose(row: ModelFile) {
    pick(row)
    host.setStatus(t('file-picked', fileBaseName(row.path)))
  }

  /** What typing in the file field does: it filters what the folder gave and
   * leaves no option picked (22 P.3). */
  function onFileChange(value: string) {
    setText(value)
    setPicked('')
    setListOpen(true)
    setActive(null)
    host.setError('model', undefined)
    host.onEdit?.('file')
  }

  function onFileKey(e: KeyboardEvent<HTMLInputElement>) {
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
      if (shown.length === 0) {
        // A folder still being read opens the list the moment its rows land.
        if (folder.state === 'loading') setListOpen(true)
        return
      }
      e.preventDefault()
      if (!listOpen) {
        setListOpen(true)
        setActive(0)
        return
      }
      setActive((at) => {
        const last = shown.length - 1
        const cur = at ?? (e.key === 'ArrowDown' ? -1 : last)
        const next = e.key === 'ArrowDown' ? cur + 1 : cur - 1
        return Math.max(Math.min(next, last), 0)
      })
      return
    }
    if (e.key === 'Enter') {
      // Enter picks the active option; with none active, and with the list
      // closed, it is the form's own and submits (22 C.8).
      if (activeAt === null) return
      e.preventDefault()
      const row = shown[activeAt]
      if (row !== undefined) pick(row)
      return
    }
    if (e.key === 'Escape') {
      // Escape closes the list and keeps the text, and the form stays open
      // (22 P.3): the key never reaches the form's own Escape.
      if (!listOpen) return
      e.stopPropagation()
      e.preventDefault()
      setListOpen(false)
      setActive(null)
    }
  }

  /** A draft model names only a tag (38 F.5): a quant whose value has `hf-file`
   * is refused for it. */
  function refuses(row: HfFile): boolean {
    return kind === 'draft' && row.value['hf-file'] !== undefined
  }

  /** Makes the listing in flight, if any, stale (22 E.3). */
  function invalidate() {
    listing.current += 1
    readingRef.current = false
    setReading(false)
    host.setStatus('')
  }

  /** Show quants (22 P.8, P.9, P.9a, P.10, P.10a): the field's text reduced to
   * a repo id and read once, the loading line and the inactive button while the
   * read runs, a second press sending nothing. The listing's pick on arrival is
   * the row of the host's saved file, else of the field's `:TAG`, else the
   * default one, else none. */
  async function showQuants() {
    if (readingRef.current) return
    const parsed = repoOf(hfText)
    if (parsed === null) {
      // The page's own check of the rule the bff checks: the words under the
      // field, the focus there, nothing sent.
      flushSync(() => host.setError('hf', t('field-error-hf-repo')))
      document.getElementById(ids.hf)?.focus()
      return
    }
    readingRef.current = true
    setReading(true)
    const mine = ++listing.current
    host.setAlert(null)
    setGated(null)
    setQuants(null)
    setQuantAt(null)
    setHfPick(null)
    host.setStatus(t('hf-quants-loading', parsed.repo))
    let answer: Reply | undefined
    try {
      answer = await call(
        `/api/hf/files?repo=${encodeURIComponent(parsed.repo)}`,
      )
    } catch {
      answer = undefined
    }
    // A listing that was made stale while it ran touches nothing.
    if (listing.current !== mine) return
    readingRef.current = false
    setReading(false)
    host.setStatus('')
    const reply = answer
    if (reply === undefined) {
      host.setAlert({ text: t('request-failed'), signIn: false })
      return
    }
    if (sessionEnded(reply)) {
      // A sign-in from here returns the focus to the button (22 P.10).
      host.onSession('quants')
      host.setAlert({ text: t('session-ended-retry'), signIn: true })
      return
    }
    if (sessionRevoked(reply)) {
      host.setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    const files =
      reply.ok && isRecord(reply.body) && Array.isArray(reply.body.files)
        ? (reply.body.files as HfFile[])
        : null
    if (reply.ok) {
      // A 200 that lists no file, or lists what the page cannot read, is the
      // same words: the bff answers a repo with no GGUF 502 hf-bad-answer, so a
      // 200 with nothing is an answer that cannot be read (22 P.9a).
      if (files === null || files.length === 0 || !files.every(isHfFile)) {
        host.setAlert({ text: t('api-hf-bad-answer'), signIn: false })
        return
      }
      setQuants(files)
      host.onListing?.(parsed.repo, reply.body as Record<string, unknown>)
      host.onEdit?.('hf')
      const saved = host.preferFile?.()
      const savedAt =
        saved === undefined
          ? -1
          : files.findIndex((r) => r.value['hf-file'] === saved)
      const tagged =
        parsed.tag === ''
          ? -1
          : files.findIndex(
              (r) =>
                !refuses(r) && r.tag.toLowerCase() === parsed.tag.toLowerCase(),
            )
      const at =
        savedAt >= 0
          ? savedAt
          : tagged >= 0
            ? tagged
            : files.findIndex((r) => r.default && !refuses(r))
      if (at >= 0) {
        const row = files[at]!
        // The pick writes its value into the field (22 P.9) and leaves the
        // focus on the button: the radios are the answer.
        setQuantAt(at)
        setHfPick(row.value)
        setHfText(row.value['hf-repo'])
      }
      return
    }
    const refusal = refusalOf(reply.body, HF_REFUSALS)
    if (refusal?.field === 'hf') {
      // 400 hf-repo-invalid is the bff's check of the rule the page checked
      // first, so it goes under the field, as that does.
      flushSync(() => host.setError('hf', refusal.text))
      document.getElementById(ids.hf)?.focus()
      return
    }
    if (refusal?.key === 'hf-repo-unavailable') setGated(parsed.repo)
    host.setAlert({ text: refusal?.text ?? t('request-failed'), signIn: false })
  }

  /** An edit of the repo field (22 P.11): what the listing gave goes, the pick
   * with it, the status line and the alert. Silently, and no focus moves. */
  function onHfChange(value: string) {
    invalidate()
    setHfText(value)
    setQuants(null)
    setQuantAt(null)
    setHfPick(null)
    host.setStatus('')
    host.setAlert(null)
    setGated(null)
    host.setError('hf', undefined)
    host.onEdit?.('hf')
  }

  /** The Search dialog's Choose (38 S.10): the listing it read becomes the
   * field's, the chosen quant checked as a click on it checks it, and the
   * field's status line says so. */
  function fill(files: HfFile[], at: number) {
    const row = files[at]
    if (row === undefined || refuses(row)) return
    invalidate()
    host.setAlert(null)
    setGated(null)
    host.setError('hf', undefined)
    setQuants(files)
    setQuantAt(at)
    setHfPick(row.value)
    setHfText(row.value['hf-repo'])
    host.onEdit?.('hf')
    host.setStatus(t('quant-picked', row.value['hf-repo']))
  }

  /** A read of the Search dialog answered that the session is gone (or no
   * longer an administrator's): the field says so, and a sign-in from there
   * puts the focus back on Show quants (38 S.6). */
  function sessionLost(revoked: boolean) {
    if (revoked) {
      host.setAlert({ text: t('session-revoked'), signIn: false })
      return
    }
    host.onSession('quants')
    host.setAlert({ text: t('session-ended-retry'), signIn: true })
  }

  /** A switch of the source drops the gated line (33 E3.3). */
  function dropGated() {
    setGated(null)
  }

  /** Checking a quant (22 P.9): its pair is the pick, its `hf-repo` is what the
   * field shows, and the focus stays where the visitor left it. */
  function pickQuant(at: number) {
    const row = quants?.[at]
    if (row === undefined || refuses(row)) return
    setQuantAt(at)
    setHfPick(row.value)
    setHfText(row.value['hf-repo'])
    host.onEdit?.('hf')
  }

  /** The picker as the host last saved it: the typed text and the listing go. */
  function reset(next: { text?: string; hfText?: string } = {}) {
    invalidate()
    setText(next.text ?? '')
    setPicked('')
    setListOpen(false)
    setActive(null)
    setHfText(next.hfText ?? '')
    setGated(null)
    setQuants(null)
    setQuantAt(null)
    setHfPick(null)
  }

  return {
    ids,
    kind,
    refuses,
    ensureFolder,
    text,
    setText,
    picked,
    setPicked,
    folder,
    setFolder,
    canRetry,
    setCanRetry,
    shown,
    expanded,
    activeAt,
    dir,
    folderText,
    listOpen,
    setListOpen,
    pick,
    choose,
    onFileChange,
    onFileKey,
    readFolder,
    hfText,
    setHfText,
    quants,
    quantAt,
    hfPick,
    reading,
    showQuants,
    onHfChange,
    pickQuant,
    reset,
    invalidate,
    gated,
    dropGated,
    fill,
    sessionLost,
  }
}

export type ModelSource = ReturnType<typeof useModelSource>

/** The picker's fields: the file combobox with its list, the folder's line and
 * its retry, the repo field with Show quants, and the quants the listing gave.
 * The host says which choice is checked, the texts under the fields and what a
 * session that ended does. A field of the choice that is not checked stays
 * mounted behind `hidden`, so what was typed in it stays (22 P.1). */
export function ModelSourceFields({
  ctl,
  source,
  errors,
  fileNote,
  hfNote,
  hideCount,
  onSignIn,
  fileLabel = t('model-profile-model-file'),
  fileWords,
  hfLabel = t('model-profile-hf-repo'),
  hfWords,
  noHf = false,
  about = true,
  hfHint,
  sidecarLines,
  elsewhere,
  hfElsewhere,
  fileDescribed,
}: {
  ctl: ModelSource
  source: 'file' | 'hf' | 'repo' | null
  errors: { model?: string; hf?: string; quants?: string }
  /** A line the file field is described by, such as the kept value's. */
  fileNote?: string
  hfNote?: string
  /** The folder's count line says nothing: a kept value makes it no answer. */
  hideCount?: boolean
  /** The folder's Sign in. */
  onSignIn: () => void
  /** The file field's and the repo field's labels: the main model's unless the
   * host is the projector's or the draft's (38 F). */
  fileLabel?: string
  /** The file field's visible words, when its name is longer (39 DL1.1). */
  fileWords?: string
  hfLabel?: string
  /** The repo field's visible words, when its name is longer (39 DL1.1). */
  hfWords?: string
  /** The projector has no Hugging Face choice (38 F.3). */
  noHf?: boolean
  /** The fields' About toggles and hints: the main model's only. */
  about?: boolean
  /** The repo field's About text: the create form's download hint (brief 48,
   *  48.3). */
  hfHint?: string
  /** Brief 50 (50.2): the picked quant's sidecar lines, worded by the host;
   *  they sit in the quants fieldset after its last radio, and the fieldset
   *  describes itself with them, the projector's first. */
  sidecarLines?: { mmproj?: string; drafter?: string }
  /** Brief 41 (D1): the file's pick changed elsewhere; its line sits under the field. */
  elsewhere?: ElsewhereProp
  /** Brief 41 (F1.7): the repo's pick changed elsewhere; its line sits under the repo field (40 F.13). */
  hfElsewhere?: ElsewhereProp
  /** Brief 49: ids the file combobox describes itself with beyond the above,
   *  the host's own lines (the page's notice and changed text) last. */
  fileDescribed?: string
}) {
  const off = useContext(FieldsOff)
  const { ids } = ctl
  // The sidecar lines the fieldset describes itself with (brief 50, 50.2),
  // the projector's first, as the lines read.
  const sidecarRefs = [
    ...(sidecarLines?.mmproj === undefined ? [] : [`${ids.quant}-mmproj`]),
    ...(sidecarLines?.drafter === undefined ? [] : [`${ids.quant}-drafter`]),
  ]
  const describes = (
    id: string,
    error: string | undefined,
    note?: string,
    extra?: string,
  ) => {
    const refs = [
      ...(note === undefined ? [] : [`${id}-note`]),
      ...(error === undefined ? [] : [`${id}-error`]),
      ...(extra === undefined ? [] : [extra]),
    ]
    return refs.length === 0
      ? {}
      : {
          'aria-describedby': refs.join(' '),
          ...(error === undefined ? {} : { 'aria-invalid': true as const }),
        }
  }
  return (
    <>
      <CreateField
        id={ids.file}
        label={fileLabel}
        words={fileWords}
        hint={about ? fileHintOf(ctl.folder) : undefined}
        error={errors.model}
        hidden={source !== 'file'}
        after={
          <>
            {elsewhere === undefined ? null : (
              <ElsewhereLine label={fileLabel} elsewhere={elsewhere} />
            )}
            {/* The suggestions the box points at (22 P.3): a listbox in the
                form's flow under the input, never floating, `hidden` while
                closed. */}
            <ul
              id={ids.list}
              className="tag-options"
              role="listbox"
              aria-label={fileLabel}
              hidden={!ctl.expanded}
            >
              {ctl.shown.slice(0, OPTION_MAX).map((row, at) => (
                <li
                  key={row.path}
                  id={`${ids.list}-option-${at}`}
                  role="option"
                  aria-selected={row.path === ctl.picked}
                  onMouseDown={(e) => {
                    // Chosen as the click ends, so the box never loses it first
                    // (15 C2.4).
                    e.preventDefault()
                  }}
                  onClick={() => ctl.pick(row)}
                >
                  {fileOption(row, ctl.dir)}
                </li>
              ))}
            </ul>
            {fileNote !== undefined && (
              <p id={`${ids.file}-note`} className="muted">
                {fileNote}
              </p>
            )}
            <p role="status" className="save-status" aria-live="polite">
              {/* The folder's line is the file choice's own: with another
                  choice checked it says nothing (22 P.6, P.11). */}
              {source === 'file' && hideCount !== true ? ctl.folderText : ''}
            </p>
            {ctl.canRetry && (
              <button
                type="button"
                className="secondary"
                onClick={() => {
                  ctl.setFolder({ state: 'loading' })
                  void ctl.readFolder()
                }}
              >
                {t('model-files-retry')}
              </button>
            )}
            {ctl.folder.state === 'session' && (
              <button
                type="button"
                id={`${ids.file}-sign-in`}
                className="secondary"
                onClick={onSignIn}
              >
                {t('session-sign-in')}
              </button>
            )}
          </>
        }
      >
        <input
          disabled={off}
          id={ids.file}
          type="text"
          className="mono"
          role="combobox"
          aria-autocomplete="list"
          aria-controls={ids.list}
          aria-expanded={ctl.expanded}
          {...(ctl.activeAt === null
            ? {}
            : {
                'aria-activedescendant': `${ids.list}-option-${ctl.activeAt}`,
              })}
          spellCheck={false}
          autoCapitalize="off"
          autoCorrect="off"
          autoComplete="off"
          value={ctl.text}
          onChange={(e) => ctl.onFileChange(e.target.value)}
          onKeyDown={ctl.onFileKey}
          onClick={() => {
            // A click in the box asks for the list (22 P.3).
            ctl.setListOpen(true)
          }}
          onBlur={() => {
            // A box the visitor left has no list open under it (22 P.3). The
            // options keep the focus, so a click on one is no blur.
            ctl.setListOpen(false)
          }}
          {...describes(
            ids.file,
            errors.model,
            fileNote,
            [elsewhere?.id, fileDescribed]
              .filter((id) => id !== undefined)
              .join(' ') || undefined,
          )}
        />
        <FileBrowse ctl={ctl} kind={ctl.kind} label={fileLabel} />
      </CreateField>
      {!noHf && (
        <>
          <CreateField
            id={ids.hf}
            label={hfLabel}
            words={hfWords}
            hint={about ? hfHint : undefined}
            error={errors.hf}
            hidden={source !== 'hf'}
            after={
              <>
                {hfElsewhere === undefined ? null : (
                  <ElsewhereLine label={hfLabel} elsewhere={hfElsewhere} />
                )}
                {hfNote !== undefined && (
                  <p id={`${ids.hf}-note`} className="muted">
                    {hfNote}
                  </p>
                )}
                <div className="field-control">
                  <button
                    id={ids.show}
                    type="button"
                    className="secondary"
                    aria-disabled={ctl.reading ? 'true' : undefined}
                    onClick={() => void ctl.showQuants()}
                  >
                    {t('hf-show-quants')}
                  </button>
                  <HfSearch ctl={ctl} label={hfLabel} />
                </div>
                {ctl.gated !== null && (
                  <p className="hf-gated">
                    <a
                      href={hfRepoHref(ctl.gated)}
                      target="_blank"
                      rel="noopener noreferrer"
                    >
                      {t('hf-repo-open', ctl.gated)}
                    </a>{' '}
                    <a href="#/node" target="_blank" rel="noopener noreferrer">
                      {t('hf-repo-account')}
                    </a>
                  </p>
                )}
              </>
            }
          >
            <input
              disabled={off}
              id={ids.hf}
              type="text"
              className="mono"
              spellCheck={false}
              autoCapitalize="off"
              autoCorrect="off"
              autoComplete="off"
              value={ctl.hfText}
              onChange={(e) => ctl.onHfChange(e.target.value)}
              {...describes(ids.hf, errors.hf, hfNote, hfElsewhere?.id)}
            />
          </CreateField>
          {ctl.quants !== null && (
            /* The quants the listing gave (22 P.9): one radio per file, in the
           reply's order, the fieldset named by its legend. An edit of the
           field drops it (22 P.11), and it is closed with the choice. */
            <fieldset
              className="field hf-quants"
              hidden={source !== 'hf'}
              aria-labelledby={`${ids.hf}-quants-label`}
              {...(sidecarRefs.length === 0
                ? {}
                : { 'aria-describedby': sidecarRefs.join(' ') })}
            >
              <legend>
                <span className="field-label" id={`${ids.hf}-quants-label`}>
                  {t('hf-quant-legend')}
                </span>
              </legend>
              <div className="field-control">
                {ctl.quants.map((row, at) => (
                  <label key={`${row.tag}:${row.value['hf-file'] ?? ''}`}>
                    <input
                      type="radio"
                      name={ids.quant}
                      checked={ctl.quantAt === at}
                      onChange={() => ctl.pickQuant(at)}
                      disabled={off || ctl.refuses(row)}
                    />
                    <span>
                      <span className={ctl.refuses(row) ? 'muted' : undefined}>
                        {quantLabel(row)}
                      </span>
                      {ctl.refuses(row) && (
                        <>
                          {' '}
                          <span className="muted">
                            {t('hf-quant-draft-ambiguous')}
                          </span>
                        </>
                      )}
                    </span>
                  </label>
                ))}
                {/* The picked quant's sidecar lines (brief 50, 50.2): after the
                    last radio, in the group's own column. */}
                {sidecarLines?.mmproj !== undefined && (
                  <p className="muted" id={`${ids.quant}-mmproj`}>
                    {sidecarLines.mmproj}
                  </p>
                )}
                {sidecarLines?.drafter !== undefined && (
                  <p className="muted" id={`${ids.quant}-drafter`}>
                    {sidecarLines.drafter}
                  </p>
                )}
              </div>
              {errors.quants !== undefined && (
                <FieldError id={`${ids.quant}-error`} text={errors.quants} />
              )}
            </fieldset>
          )}
        </>
      )}
    </>
  )
}

/** The file field's About text (29 F3c.7): the folder's own `dir` once its read
 * answered with one, the general hint while it loads, failed or is unreadable. */
export function fileHintOf(folder: Folder): string {
  const dir =
    folder.state === 'ready' || folder.state === 'empty' ? folder.dir : ''
  return dir === '' ? t('model-file-hint') : t('model-file-hint-folder', dir)
}

/** The folder's one state line's text (22 P.6): one of the states, the walk's
 * own truncation said after the count. A draft's field with nothing matching
 * says the folder holds no drafter at all when it does (brief 46, 46.4). */
export function folderTextOf(
  folder: Folder,
  matching: number,
  kind: FileKind = 'model',
): string {
  switch (folder.state) {
    case 'loading':
      return t('model-files-loading')
    case 'empty':
      return t('model-files-empty', folder.dir)
    case 'unreadable':
      return t('model-files-unreadable', folder.arg)
    case 'failed':
      return t('model-files-failed')
    case 'session':
      return t('session-ended-retry')
    case 'ready': {
      const noDrafter =
        kind === 'draft' &&
        matching === 0 &&
        !folder.rows.some((r) => drafterKindOf(fileBaseName(r.path)) !== null)
      const one =
        matching > OPTION_MAX
          ? t('model-files-more', String(OPTION_MAX), String(matching))
          : matching === 1
            ? t('model-files-count-one')
            : matching === 0
              ? noDrafter
                ? t('model-files-no-drafter')
                : t('model-files-no-match')
              : t('model-files-count', String(matching))
      return folder.truncated ? `${one} ${t('model-files-truncated')}` : one
    }
  }
}

/** One field of the create form (fe/DESIGN.md 5.2): its label with the About
 * toggle, the hint behind it, the control, what the control's own line adds
 * under it, and the refusal's text last. `hidden` keeps the field of the choice
 * that is not checked mounted, so what was typed in it stays (22 P.1). */
export function CreateField({
  id,
  label,
  words,
  hint,
  error,
  hidden = false,
  after,
  children,
}: {
  id: string
  label: string
  /** The words the label shows when they are not the name (39 DL1.1): the
   * name stays whole in a visually hidden span beside them. */
  words?: string
  /** The About text; the projector's and the draft's fields have none (38 F). */
  hint: string | undefined
  /** The refusal's text under the control, when there is one. */
  error: string | undefined
  hidden?: boolean
  /** What the control adds under it: the listbox and the folder's line. */
  after?: ReactNode
  children: ReactNode
}) {
  const [open, setOpen] = useState(false)
  const hintId = `${id}-hint`
  return (
    <div className="field" hidden={hidden}>
      <div className="field-label">
        <label htmlFor={id}>
          {words === undefined ? (
            label
          ) : (
            <>
              <span aria-hidden="true">{words}</span>{' '}
              <span className="visually-hidden">{label}</span>
            </>
          )}
        </label>
        {/* The toggle of Field.tsx's About, with its name built from the label
            as an `aria-label` instead of a hidden span: the form's field names
            the control and nothing else carries that text, so a reader and a
            test find the label once (22 C.2, 22 C.8). */}
        {hint !== undefined && (
          <button
            type="button"
            className="about"
            aria-expanded={open}
            aria-controls={hintId}
            aria-label={`${t('field-about')} ${label}`}
            onClick={() => setOpen((o) => !o)}
          >
            {t('field-about')}
          </button>
        )}
      </div>
      {hint !== undefined && <Hint id={hintId} text={hint} open={open} />}
      <div className="field-control">{children}</div>
      {/* What the control adds goes in one element of its own, so the 45em
          field rule places the whole of it in the control column: left as the
          field's own children, the list and the line fell into the 200 px
          label column (22C1 review D1, as 19 LS1 D1 and 21 TP1 D1). */}
      {after !== undefined && <div>{after}</div>}
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
    </div>
  )
}
