// The Browse dialog of a model file field (fe/briefs/38-file-pickers.md, 38B):
// the folder the field already read, listed by folder, narrowed by a filter,
// and a pick that only Choose writes into the field. The button sits after the
// field's combobox; the dialog is rendered into the body, because both hosts
// are inside a form. Every text is in strings/en_US.json.
import {
  useDeferredValue,
  useEffect,
  useId,
  useMemo,
  useRef,
  useState,
} from 'react'
import { createPortal } from 'react-dom'
import Dialog from './Dialog.tsx'
import { Icon } from './Icon.tsx'
import {
  fileBaseName,
  fileRelative,
  fileSize,
  folderTextOf,
  offersName,
  type FileKind,
  type ModelFile,
  type ModelSource,
} from './ModelSource.tsx'
import { t } from './strings.ts'

/** The rows the dialog shows at most (38 decision 4). */
const SHOWN_MAX = 200

function titleOf(kind: FileKind): string {
  switch (kind) {
    case 'model':
      return t('browse-title-model')
    case 'mmproj':
      return t('browse-title-mmproj')
    case 'draft':
      return t('browse-title-draft')
    case 'table':
      return t('browse-title-ple')
  }
}

/** What a Browse dialog reads from its field: the folder (the field's own, or
 * a page's shared read) and what Choose does with the picked row. */
export type BrowseSource = Pick<
  ModelSource,
  'ids' | 'folder' | 'setFolder' | 'canRetry' | 'readFolder' | 'picked'
> & { choose: (row: ModelFile) => void }

type Entry = { row: ModelFile; folder: string; name: string }

/** The Browse button of a field and the dialog it opens. The filter and the
 * checkbox live here, so they outlive a closed dialog (38 decision 8). */
export function FileBrowse({
  ctl,
  kind,
  label,
  disabled,
}: {
  ctl: BrowseSource
  kind: FileKind
  /** The field's label, said after Browse to a screen reader. */
  label: string
  /** The field is off while a save runs (brief 103, 103.6). */
  disabled?: boolean
}) {
  const [open, setOpen] = useState(false)
  const [filter, setFilter] = useState('')
  const [all, setAll] = useState(false)
  const button = useRef<HTMLButtonElement>(null)
  const wasOpen = useRef(false)
  const toSignIn = useRef(false)
  const signInId = `${ctl.ids.file}-sign-in`

  // A closed dialog gives the focus back to Browse, or to the field's Sign in
  // when the read that closed it ended the session (38 B.7, B.10).
  useEffect(() => {
    if (open) {
      wasOpen.current = true
      return
    }
    if (!wasOpen.current) return
    wasOpen.current = false
    const target = toSignIn.current ? document.getElementById(signInId) : null
    toSignIn.current = false
    ;(target ?? button.current)?.focus()
  }, [open, signInId])

  return (
    <>
      <button
        ref={button}
        type="button"
        className="secondary"
        disabled={disabled}
        onClick={() => setOpen(true)}
      >
        <Icon name="folder-open" />
        {t('file-browse')}{' '}
        <span className="visually-hidden">{t('file-browse-for', label)}</span>
      </button>
      {open &&
        createPortal(
          <BrowseDialog
            ctl={ctl}
            kind={kind}
            filter={filter}
            setFilter={setFilter}
            all={all}
            setAll={setAll}
            onClose={(to) => {
              toSignIn.current = to === 'sign-in'
              setOpen(false)
            }}
          />,
          document.body,
        )}
    </>
  )
}

function BrowseDialog({
  ctl,
  kind,
  filter,
  setFilter,
  all,
  setAll,
  onClose,
}: {
  ctl: BrowseSource
  kind: FileKind
  filter: string
  setFilter: (text: string) => void
  all: boolean
  setAll: (all: boolean) => void
  onClose: (to: 'button' | 'sign-in') => void
}) {
  const id = useId()
  const { folder } = ctl
  const [choice, setChoice] = useState<string | null>(null)
  const selected = choice ?? ctl.picked
  const query = useDeferredValue(filter).trim().toLowerCase()
  const checked = useRef<HTMLInputElement>(null)

  /** The offered files the filter keeps, by folder then name. */
  const kept = useMemo<Entry[]>(() => {
    if (folder.state !== 'ready') return []
    return folder.rows
      .map((row) => {
        const name = fileBaseName(row.path)
        const rel = fileRelative(row.path, folder.dir)
        const dir =
          rel.length > name.length
            ? rel.slice(0, rel.length - name.length - 1)
            : ''
        return { row, folder: dir, name, rel }
      })
      .filter(
        (e) =>
          (all || offersName(kind, e.name)) &&
          (query === '' || e.rel.toLowerCase().includes(query)),
      )
      .sort((a, b) =>
        a.folder !== b.folder
          ? a.folder < b.folder
            ? -1
            : 1
          : a.name < b.name
            ? -1
            : a.name > b.name
              ? 1
              : 0,
      )
  }, [folder, all, kind, query])

  const groups = useMemo(() => {
    const out: { folder: string; entries: Entry[] }[] = []
    for (const e of kept.slice(0, SHOWN_MAX)) {
      const last = out[out.length - 1]
      if (last?.folder === e.folder) last.entries.push(e)
      else out.push({ folder: e.folder, entries: [e] })
    }
    return out
  }, [kept])

  // The current pick is in view when the dialog opens (38 B.5).
  useEffect(() => {
    checked.current?.scrollIntoView?.({ block: 'nearest' })
  }, [])

  // Choose writes only a file the list shows: a pick the filter or the cap
  // hides stays held, checked again when the list shows it (38 B.5a, B.5b).
  const chosen = kept
    .slice(0, SHOWN_MAX)
    .find((e) => e.row.path === selected)?.row

  const status = (() => {
    if (folder.state !== 'ready') return folderTextOf(folder, 0, kind)
    if (kept.length === 0 && query === '' && !all)
      // A draft's folder with no drafter says so (brief 46, 46.5); the table
      // offers every file, so its empty folder says what the folder says (103.7).
      return kind === 'draft'
        ? t('browse-none-drafter')
        : kind === 'table'
          ? folderTextOf(folder, 0, kind)
          : t('browse-none-of-kind')
    const count =
      kept.length > SHOWN_MAX
        ? t('browse-more', String(SHOWN_MAX), String(kept.length))
        : kept.length === 0
          ? t('browse-no-match')
          : kept.length === 1
            ? t('browse-count-one')
            : t('browse-count', String(kept.length))
    return [
      count,
      folder.truncated ? t('model-files-truncated') : '',
      chosen === undefined ? t('browse-pick-one') : '',
    ]
      .filter((p) => p !== '')
      .join(' ')
  })()

  function choose() {
    if (chosen === undefined) return
    ctl.choose(chosen)
    onClose('button')
  }

  async function readAgain() {
    ctl.setFolder({ state: 'loading' })
    const next = await ctl.readFolder()
    if (next.state === 'session') onClose('sign-in')
  }

  const dir =
    folder.state === 'ready' || folder.state === 'empty' ? folder.dir : ''
  return (
    <Dialog wide title={titleOf(kind)} onClose={() => onClose('button')}>
      {/* The enter of the filter submits nothing: not this form, and, through
          the portal's React tree, not the host's either. */}
      <form
        onSubmit={(e) => {
          e.preventDefault()
          e.stopPropagation()
        }}
      >
        {dir !== '' && <p className="muted mono">{t('browse-in', dir)}</p>}
        <div className="field-control">
          <label htmlFor={`${id}-filter`}>{t('browse-filter')}</label>
          <input
            id={`${id}-filter`}
            type="search"
            value={filter}
            autoComplete="off"
            onChange={(e) => setFilter(e.target.value)}
          />
          {/* The draft lists the drafters only, so there is nothing to show
              every file for (brief 46, 46.5). */}
          {kind !== 'draft' && kind !== 'table' && (
            <label className="check">
              <input
                type="checkbox"
                checked={all}
                onChange={(e) => setAll(e.target.checked)}
              />
              {t('browse-show-all')}
            </label>
          )}
        </div>
        <div className="browse-list">
          <fieldset>
            <legend className="visually-hidden">{t('browse-files')}</legend>
            {groups.map((g) => (
              <fieldset key={g.folder}>
                <legend className={g.folder === '' ? undefined : 'mono'}>
                  {g.folder === '' ? t('browse-top') : g.folder}
                </legend>
                {g.entries.map((e) => (
                  <label key={e.row.path}>
                    <input
                      ref={e.row.path === selected ? checked : undefined}
                      type="radio"
                      name={`${id}-file`}
                      checked={e.row.path === selected}
                      onChange={() => setChoice(e.row.path)}
                    />
                    <span>
                      <span className="mono">{e.name}</span>
                      {`, ${fileSize(e.row.size)}${
                        e.row.shards > 1
                          ? `, ${t('model-file-parts', String(e.row.shards))}`
                          : ''
                      }`}
                    </span>
                  </label>
                ))}
              </fieldset>
            ))}
          </fieldset>
        </div>
        <p
          id={`${id}-status`}
          role="status"
          className="save-status"
          aria-live="polite"
        >
          {status}
        </p>
        {ctl.canRetry && (
          <button
            type="button"
            className="secondary"
            onClick={() => void readAgain()}
          >
            {t('model-files-retry')}
          </button>
        )}
        <div className="dialog-actions">
          <button
            type="button"
            className="primary"
            aria-disabled={chosen === undefined ? 'true' : undefined}
            aria-describedby={chosen === undefined ? `${id}-status` : undefined}
            onClick={choose}
          >
            {t('dialog-choose')}
          </button>
          <button
            type="button"
            className="secondary"
            onClick={() => onClose('button')}
          >
            {t('dialog-cancel')}
          </button>
        </div>
      </form>
    </Dialog>
  )
}
