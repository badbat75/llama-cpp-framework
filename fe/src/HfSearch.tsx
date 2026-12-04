// The Search Hugging Face dialog of the main model field (fe/briefs/38-file-
// pickers.md, 38S): a query and a sort, the repositories GET /api/hf/search
// finds, then the chosen repo's quants (GET /api/hf/files), and a Choose that
// fills the field as Show quants and a click would. Two steps in one dialog,
// rendered into the body (both hosts are inside a form). What it asked and
// found outlives the closed dialog (38 decision 8), so the state lives here,
// not in the dialog. Every text is in strings/en_US.json.
import { useEffect, useId, useRef, useState } from 'react'
import { createPortal, flushSync } from 'react-dom'
import {
  call,
  isRecord,
  sessionEnded,
  sessionRevoked,
  type Reply,
} from './api.ts'
import Dialog from './Dialog.tsx'
import { FieldError } from './Field.tsx'
import { Icon } from './Icon.tsx'
import {
  HF_REFUSALS,
  hfRepoHref,
  isHfFile,
  quantLabel,
  repoOf,
  type HfFile,
  type ModelSource,
} from './ModelSource.tsx'
import { refusalOf, type RefusalTable } from './refusal.ts'
import { t } from './strings.ts'

type Sort = 'downloads' | 'likes' | 'updated'

/** One repository of the search answer (38 H.1). */
type Repo = {
  repo: string
  downloads: number
  likes: number
  updated: string | null
  gated: boolean
  params: number | null
  kind: 'moe' | 'dense' | null
  quants: string[]
}

type Found = { query: string; repos: Repo[]; more: boolean }

type Listing =
  | { state: 'loading' }
  | { state: 'failed' }
  | { state: 'ready'; files: HfFile[]; at: number | null }

/** The search's refusals, one literal t() call per key; a key not here is
 * `request-failed`. */
const SEARCH_REFUSALS: RefusalTable = {
  text: (key) => {
    switch (key) {
      case 'hf-search-invalid':
        return t('api-hf-search-invalid')
      case 'hf-rate-limited':
        return t('api-hf-rate-limited')
      case 'hf-busy':
        return t('api-hf-busy')
      case 'hf-unreachable':
        return t('api-hf-unreachable')
      case 'hf-bad-answer':
        return t('api-hf-bad-answer')
      case 'hf-tool-missing':
        return t('api-hf-tool-missing')
      default:
        return undefined
    }
  },
  field: () => undefined,
}

function isRepo(value: unknown): value is Repo {
  return (
    isRecord(value) &&
    typeof value.repo === 'string' &&
    typeof value.downloads === 'number' &&
    typeof value.likes === 'number' &&
    (value.updated === null || typeof value.updated === 'string') &&
    typeof value.gated === 'boolean' &&
    (value.params === null || typeof value.params === 'number') &&
    (value.kind === null || value.kind === 'moe' || value.kind === 'dense') &&
    Array.isArray(value.quants) &&
    value.quants.every((q) => typeof q === 'string')
  )
}

/** A count as `pai`'s `format_count` writes it: 1.2M, 644.6k. */
function count(n: number): string {
  if (n < 1_000) return String(n)
  if (n < 999_950) return `${(n / 1e3).toFixed(1)}k`
  return `${(n / 1e6).toFixed(1)}M`
}

/** A parameter count as `pai`'s `format_params` writes it: 8.2B, 235B, 600M. */
function params(n: number): string {
  if (n >= 1e12) return `${(n / 1e12).toFixed(1)}T`
  if (n >= 100e9) return `${(n / 1e9).toFixed(0)}B`
  if (n >= 1e9) return `${(n / 1e9).toFixed(1)}B`
  if (n >= 1e6) return `${(n / 1e6).toFixed(0)}M`
  return String(n)
}

/** The kind marker of a result: `MoE 30.5B`, `dense 8.2B`, the word alone when
 * Hugging Face gave no count. */
function markerOf(r: Repo): string {
  if (r.kind === null) return ''
  if (r.params === null)
    return r.kind === 'moe' ? t('hf-result-moe') : t('hf-result-dense')
  return r.kind === 'moe'
    ? t('hf-result-moe-params', params(r.params))
    : t('hf-result-dense-params', params(r.params))
}

/** The facts line of a result (38 section 2). */
function factsOf(r: Repo): string {
  const date = r.updated === null ? '' : r.updated.slice(0, 10)
  return [
    date === ''
      ? t('hf-result-facts-undated', count(r.downloads), count(r.likes))
      : t('hf-result-facts', count(r.downloads), count(r.likes), date),
    r.gated ? t('hf-result-gated') : '',
    markerOf(r),
    [
      ...r.quants.slice(0, 5),
      r.quants.length > 5 ? `+${r.quants.length - 5}` : '',
    ]
      .filter((q) => q !== '')
      .join(' '),
  ]
    .filter((p) => p !== '')
    .join(', ')
}

/** The wait before a changed sort searches again (38 decision 6). */
const SORT_WAIT_MS = 500

/** The opener and the dialog it opens. */
export function HfSearch({
  ctl,
  label,
}: {
  ctl: ModelSource
  /** The field's label, said after the button's words to a screen reader. */
  label: string
}) {
  const id = useId()
  const [open, setOpen] = useState(false)
  const [query, setQuery] = useState('')
  const [sort, setSort] = useState<Sort>('downloads')
  const [found, setFound] = useState<Found | null>(null)
  const [running, setRunning] = useState<string | null>(null)
  const [queryError, setQueryError] = useState<string | undefined>()
  const [alert, setAlert] = useState<string | null>(null)
  const [step, setStep] = useState<'results' | 'quants'>('results')
  const [repo, setRepo] = useState('')
  const [listing, setListing] = useState<Listing>({ state: 'loading' })
  const [gated, setGated] = useState(false)

  const opener = useRef<HTMLButtonElement>(null)
  const queryBox = useRef<HTMLInputElement>(null)
  const heading = useRef<HTMLHeadingElement>(null)
  const sent = useRef(0)
  const busy = useRef(false)
  const read = useRef(0)
  const timer = useRef<number | undefined>(undefined)
  const wasOpen = useRef(false)
  const backTo = useRef('')
  const toSignIn = useRef(false)
  const idOf = (name: string) => `${id}-${name}`
  const resultId = (r: string) => idOf(`r-${r}`)

  useEffect(() => () => window.clearTimeout(timer.current), [])

  // The focus: on the query or the repo heading when the dialog opens, on the
  // heading when a result is opened, on the result Back came from; a closed
  // dialog gives it back to the opener, or to the field's Sign in when the
  // answer that closed it ended the session (38 S.1, S.6, S.7, S.9, S.10).
  // This effect runs after the Dialog's own, so it has the last word.
  useEffect(() => {
    if (!open) {
      if (!wasOpen.current) return
      wasOpen.current = false
      let target: HTMLElement | null = null
      if (toSignIn.current) {
        // The Assets card's Sign in has the picker's id; the create form's is
        // the form's own.
        target =
          document.getElementById(`${ctl.ids.hf}-sign-in`) ??
          document.getElementById('session-sign-in')
      }
      toSignIn.current = false
      ;(target ?? opener.current)?.focus()
      return
    }
    wasOpen.current = true
    if (step === 'quants') heading.current?.focus()
    else if (backTo.current !== '') {
      document.getElementById(resultId(backTo.current))?.focus()
      backTo.current = ''
    } else queryBox.current?.focus()
    // resultId is a pure function of the id.
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [open, step, repo, ctl.ids.show])

  /** The session is gone: the field says so, and an open dialog closes onto
   * the field's Sign in. An answer that lands after the dialog was closed
   * only tells the field: the next close goes to the opener. */
  function lost(reply: Reply) {
    if (wasOpen.current) {
      toSignIn.current = sessionEnded(reply)
      setOpen(false)
    }
    ctl.sessionLost(sessionRevoked(reply))
  }

  /** The chosen repo's quants (38 S.7): its listing is the field's own read,
   * and the pick on arrival is the one the field holds, else the typed tag's,
   * else llama.cpp's default. */
  async function openRepo(name: string, tag: string) {
    const mine = ++read.current
    setRepo(name)
    setStep('quants')
    setListing({ state: 'loading' })
    setAlert(null)
    setGated(false)
    let answer: Reply | undefined
    try {
      answer = await call(`/api/hf/files?repo=${encodeURIComponent(name)}`)
    } catch {
      answer = undefined
    }
    if (read.current !== mine) return
    if (answer === undefined) {
      setListing({ state: 'failed' })
      setAlert(t('request-failed'))
      return
    }
    if (sessionEnded(answer) || sessionRevoked(answer)) {
      setListing({ state: 'failed' })
      lost(answer)
      return
    }
    const files =
      answer.ok && isRecord(answer.body) && Array.isArray(answer.body.files)
        ? (answer.body.files as unknown[])
        : null
    if (answer.ok) {
      if (files === null || files.length === 0 || !files.every(isHfFile)) {
        setListing({ state: 'failed' })
        setAlert(t('api-hf-bad-answer'))
        return
      }
      const rows = files as HfFile[]
      const held = ctl.hfPick
      const heldAt =
        held === null
          ? -1
          : rows.findIndex(
              (r) =>
                r.value['hf-repo'] === held['hf-repo'] &&
                r.value['hf-file'] === held['hf-file'],
            )
      const tagged =
        tag === ''
          ? -1
          : rows.findIndex(
              (r) =>
                !ctl.refuses(r) && r.tag.toLowerCase() === tag.toLowerCase(),
            )
      const at =
        heldAt >= 0
          ? heldAt
          : tagged >= 0
            ? tagged
            : rows.findIndex((r) => r.default && !ctl.refuses(r))
      setListing({ state: 'ready', files: rows, at: at >= 0 ? at : null })
      return
    }
    const refusal = refusalOf(answer.body, HF_REFUSALS)
    setListing({ state: 'failed' })
    setGated(refusal?.key === 'hf-repo-unavailable')
    setAlert(refusal?.text ?? t('request-failed'))
  }

  /** One search (38 S.3): the latest asked is the one that counts, so the
   * answer of an earlier one touches nothing. */
  async function run(text: string, by: Sort) {
    window.clearTimeout(timer.current)
    const mine = ++sent.current
    busy.current = true
    setRunning(text)
    setAlert(null)
    let answer: Reply | undefined
    try {
      answer = await call(
        `/api/hf/search?q=${encodeURIComponent(text)}&sort=${by}`,
      )
    } catch {
      answer = undefined
    }
    if (sent.current !== mine) return
    busy.current = false
    setRunning(null)
    if (
      answer !== undefined &&
      (sessionEnded(answer) || sessionRevoked(answer))
    ) {
      lost(answer)
      return
    }
    const body = answer?.ok === true ? answer.body : null
    if (
      answer === undefined ||
      (answer.ok && !(isRecord(body) && Array.isArray(body.repos)))
    ) {
      showAlert(
        answer === undefined ? t('request-failed') : t('api-hf-bad-answer'),
      )
      return
    }
    if (!answer.ok) {
      showAlert(
        refusalOf(answer.body, SEARCH_REFUSALS)?.text ?? t('request-failed'),
      )
      return
    }
    const b = body as Record<string, unknown>
    const repos = (b.repos as unknown[]).filter(isRepo)
    if (typeof b.spec === 'string') {
      // A repo typed whole skips the list (38 S.8).
      setFound(null)
      void openRepo(b.spec, repoOf(text)?.tag ?? '')
      return
    }
    setFound({ query: text, repos, more: b.more === true })
  }

  /** An alert, and the focus on the query (38 S.6). */
  function showAlert(text: string) {
    flushSync(() => setAlert(text))
    queryBox.current?.focus()
  }

  function submit() {
    if (busy.current) return
    const text = query.trim()
    if (text === '') {
      flushSync(() => setQueryError(t('field-error-search-empty')))
      queryBox.current?.focus()
      return
    }
    void run(text, sort)
  }

  function changeSort(next: Sort) {
    setSort(next)
    window.clearTimeout(timer.current)
    if (found === null) return
    const text = found.query
    timer.current = window.setTimeout(() => void run(text, next), SORT_WAIT_MS)
  }

  function choose() {
    if (listing.state !== 'ready' || listing.at === null) return
    ctl.fill(listing.files, listing.at)
    setOpen(false)
  }

  const queryErrorId = idOf('query-error')
  const status = (() => {
    if (step === 'quants')
      return listing.state === 'loading' ? t('hf-quants-loading', repo) : ''
    if (running !== null) return t('hf-search-running', running)
    if (found === null) return t('hf-search-idle')
    if (found.repos.length === 0) return t('hf-search-none', found.query)
    return [
      found.repos.length === 1
        ? t('hf-search-count-one')
        : t('hf-search-count', String(found.repos.length)),
      found.more ? t('hf-search-more', String(found.repos.length)) : '',
    ]
      .filter((p) => p !== '')
      .join(' ')
  })()
  const chosen = listing.state === 'ready' ? listing.at : null

  return (
    <>
      <button
        ref={opener}
        type="button"
        className="secondary"
        onClick={() => setOpen(true)}
      >
        <Icon name="search" />
        {t('hf-search-open')}{' '}
        <span className="visually-hidden">
          {t('hf-search-open-for', label)}
        </span>
      </button>
      {open &&
        createPortal(
          <Dialog
            title={t('hf-search-title')}
            wide
            onClose={() => setOpen(false)}
          >
            {step === 'results' ? (
              <form
                role="search"
                aria-label={t('hf-search-title')}
                onSubmit={(e) => {
                  // Enter searches: not the host's form, through the portal's
                  // React tree either.
                  e.preventDefault()
                  e.stopPropagation()
                  submit()
                }}
              >
                <div className="field-control">
                  <div>
                    <label htmlFor={idOf('query')}>
                      {t('hf-search-query')}
                    </label>
                    <input
                      ref={queryBox}
                      id={idOf('query')}
                      type="search"
                      value={query}
                      autoComplete="off"
                      aria-describedby={
                        queryError === undefined
                          ? idOf('hint')
                          : `${idOf('hint')} ${queryErrorId}`
                      }
                      aria-invalid={queryError === undefined ? undefined : true}
                      onChange={(e) => {
                        setQuery(e.target.value)
                        setQueryError(undefined)
                      }}
                    />
                  </div>
                  <div>
                    <label htmlFor={idOf('sort')}>{t('hf-search-sort')}</label>
                    <select
                      id={idOf('sort')}
                      value={sort}
                      onChange={(e) => changeSort(e.target.value as Sort)}
                    >
                      <option value="downloads">
                        {t('hf-search-sort-downloads')}
                      </option>
                      <option value="likes">{t('hf-search-sort-likes')}</option>
                      <option value="updated">
                        {t('hf-search-sort-updated')}
                      </option>
                    </select>
                  </div>
                  <div>
                    <button
                      type="submit"
                      className="primary"
                      aria-disabled={running === null ? undefined : 'true'}
                    >
                      {t('hf-search-button')}
                    </button>
                  </div>
                </div>
                <p id={idOf('hint')} className="muted">
                  {t('hf-search-hint')}
                </p>
                {queryError !== undefined && (
                  <FieldError id={queryErrorId} text={queryError} />
                )}
                <p role="status" className="save-status" aria-live="polite">
                  {status}
                </p>
                {alert !== null && (
                  <p role="alert" className="save-alert">
                    {alert}
                  </p>
                )}
                <div className="browse-list">
                  <ul>
                    {(found?.repos ?? []).map((r) => (
                      <li key={r.repo}>
                        <button
                          id={resultId(r.repo)}
                          type="button"
                          className="secondary"
                          aria-labelledby={idOf(`n-${r.repo}`)}
                          aria-describedby={idOf(`f-${r.repo}`)}
                          onClick={() => void openRepo(r.repo, '')}
                        >
                          <span>
                            <span id={idOf(`n-${r.repo}`)} className="mono">
                              {r.repo}
                            </span>
                            <span id={idOf(`f-${r.repo}`)} className="muted">
                              {factsOf(r)}
                            </span>
                          </span>
                          <Icon name="chevron-right" />
                        </button>
                      </li>
                    ))}
                  </ul>
                </div>
                <div className="dialog-actions">
                  <button
                    type="button"
                    className="secondary"
                    onClick={() => setOpen(false)}
                  >
                    {t('dialog-cancel')}
                  </button>
                </div>
              </form>
            ) : (
              <form
                onSubmit={(e) => {
                  e.preventDefault()
                  e.stopPropagation()
                }}
              >
                <div>
                  <button
                    type="button"
                    className="secondary"
                    onClick={() => {
                      read.current += 1
                      backTo.current = repo
                      setAlert(null)
                      setStep('results')
                    }}
                  >
                    <Icon name="arrow-left" />
                    {t('hf-search-back')}
                  </button>
                </div>
                <h3 ref={heading} tabIndex={-1} className="mono">
                  {repo}
                </h3>
                <p>
                  <a
                    href={hfRepoHref(repo)}
                    target="_blank"
                    rel="noopener noreferrer"
                  >
                    {t('hf-repo-open', repo)}
                  </a>
                  {gated && (
                    <>
                      {' '}
                      <a
                        href="#/node"
                        target="_blank"
                        rel="noopener noreferrer"
                      >
                        {t('hf-repo-account')}
                      </a>
                    </>
                  )}
                </p>
                <p role="status" className="save-status" aria-live="polite">
                  {status}
                </p>
                {alert !== null && (
                  <p role="alert" className="save-alert">
                    {alert}
                  </p>
                )}
                <div className="browse-list">
                  {listing.state === 'ready' && (
                    <fieldset>
                      <legend className="visually-hidden">
                        {t('hf-quant-legend')}
                      </legend>
                      {listing.files.map((row, at) => (
                        <label key={`${row.tag}:${row.value['hf-file'] ?? ''}`}>
                          <input
                            type="radio"
                            name={idOf('quant')}
                            checked={listing.at === at}
                            disabled={ctl.refuses(row)}
                            onChange={() => setListing({ ...listing, at })}
                          />
                          <span>
                            <span
                              className={ctl.refuses(row) ? 'muted' : undefined}
                            >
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
                    </fieldset>
                  )}
                </div>
                <div className="dialog-actions">
                  <button
                    type="button"
                    className="primary"
                    aria-disabled={chosen === null ? 'true' : undefined}
                    onClick={choose}
                  >
                    {t('dialog-choose')}
                  </button>
                  <button
                    type="button"
                    className="secondary"
                    onClick={() => setOpen(false)}
                  >
                    {t('dialog-cancel')}
                  </button>
                </div>
              </form>
            )}
          </Dialog>,
          document.body,
        )}
    </>
  )
}
