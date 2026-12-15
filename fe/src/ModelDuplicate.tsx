// The Duplicate of a listed model (brief 85b, criteria 85.6 to 85.11): the form a
// row's Duplicate opens in place on the instance profile page, the name it offers,
// the words a sentence of the strings file carries with its links, and the arrival
// line the copy's entry page shows once. The two writes and their refusals are the
// instance profile page's (`ModelSection` in InstanceProfilePage.tsx).
import { Fragment, useEffect, type ReactNode } from 'react'
import { Hint, FieldError } from './Field.tsx'
import { t } from './strings.ts'

/** The name a copy of the model `source` is offered (85.7): its name with a
 *  trailing `-<digits>` taken off, then the lowest `-N` (N from 2) that no name in
 *  `taken` holds, compared without letter case. */
export function copyNameFor(source: string, taken: string[]): string {
  const base = source.replace(/-\d+$/, '')
  const used = new Set(taken.map((name) => name.toLowerCase()))
  let n = 2
  while (used.has(`${base}-${n}`.toLowerCase())) n += 1
  return `${base}-${n}`
}

/** A sentence of the strings file, each placeholder `{N}` given the node it names
 *  (a link, or the words of a reason). */
export function Sentence({
  text,
  nodes,
}: {
  text: string
  nodes: ReactNode[]
}) {
  return (
    <>
      {text.split(/(\{\d\})/).map((part, n) => {
        const at = /^\{(\d)\}$/.exec(part)
        return (
          <Fragment key={n}>
            {at === null ? part : nodes[Number(at[1])]}
          </Fragment>
        )
      })}
    </>
  )
}

/** The copy the page made last and went to, with the hash of its entry. The entry
 *  page takes it once, to show its arrival line (85.11); it lives in memory only,
 *  so a reload or a Back shows none, and the next hash change that does not land
 *  on that entry drops it. */
let arrival: {
  hash: string
  copy: string
  source: string
  sourceModel: string
} | null = null

function dropUnlessArrived() {
  if (arrival !== null && window.location.hash !== arrival.hash) arrival = null
  if (arrival === null)
    window.removeEventListener('hashchange', dropUnlessArrived)
}

/** The copy the page is about to show, by the hash of its entry: its id, the
 *  name sent and the source's. Called right before the hash is written. */
export function announceCopy(
  hash: string,
  copy: string,
  source: string,
  sourceModel: string,
) {
  arrival = { hash, copy, source, sourceModel }
  window.addEventListener('hashchange', dropUnlessArrived)
}

/** The names of the copy the entry at `hash` shows its arrival line for, or
 *  null. Taken once: a second call finds none. */
export function takeCopyArrival(
  hash: string,
): { copy: string; source: string; sourceModel: string } | null {
  const taken = arrival
  if (taken === null || taken.hash !== hash) return null
  arrival = null
  window.removeEventListener('hashchange', dropUnlessArrived)
  return {
    copy: taken.copy,
    source: taken.source,
    sourceModel: taken.sourceModel,
  }
}

/** The form a row's Duplicate opens after the row (85.7): the heading names the
 *  model, the name field is prefilled and focused with its text selected, the
 *  note says what the copy is, and the Duplicate and Cancel sit under it. The
 *  status line and the alert are the page's words; `error` is the words under the
 *  name field. The ids are the row's: `rowDomId` is the row's id (`rowId`). */
export function DuplicateRow({
  rowDomId,
  sourceName,
  prefill,
  busy,
  status,
  error,
  alert,
  onCopy,
  onCancel,
  onSignIn,
}: {
  rowDomId: string
  sourceName: string
  /** The name the field opens with. */
  prefill: string
  /** A copy runs: the buttons are aria-disabled. */
  busy: boolean
  status: string
  /** The words under the name field ('' when none). */
  error: string
  /** The form's alert: its content, and whether a Sign in belongs to it. */
  alert: { content: ReactNode; signIn: boolean } | null
  onCopy: (name: string) => void
  onCancel: () => void
  onSignIn: () => void
}) {
  const titleId = `${rowDomId}-copy-title`
  const nameId = `${rowDomId}-copy-name`
  const hintId = `${rowDomId}-copy-hint`
  const errorId = `${rowDomId}-copy-error`
  // The field opens focused, its text selected (85.7); the form is mounted per
  // opening, so this runs once per opening.
  useEffect(() => {
    const field = document.getElementById(nameId) as HTMLInputElement | null
    field?.focus()
    field?.select()
  }, [nameId])
  return (
    <tr className="confirm-row">
      <td colSpan={3}>
        <form
          aria-labelledby={titleId}
          onSubmit={(e) => {
            e.preventDefault()
            onCopy(nameValue(nameId))
          }}
          onKeyDown={(e) => {
            // Escape closes the form, as Cancel does; not while a copy runs.
            if (e.key === 'Escape' && !busy) onCancel()
          }}
        >
          <h3 id={titleId}>
            {t('instance-profile-duplicate-title', sourceName)}
          </h3>
          <div className="field">
            <div className="field-label">
              <label htmlFor={nameId}>
                {t('instance-profile-duplicate-name')}
              </label>
            </div>
            <div className="field-control">
              <input
                id={nameId}
                type="text"
                className="mono"
                spellCheck={false}
                autoCapitalize="off"
                autoCorrect="off"
                autoComplete="off"
                defaultValue={prefill}
                aria-invalid={error === '' ? undefined : true}
                aria-describedby={
                  error === '' ? hintId : `${hintId} ${errorId}`
                }
              />
              <Hint
                id={hintId}
                text={t('instance-profile-duplicate-name-hint')}
                open
              />
              {error !== '' && <FieldError id={errorId} text={error} />}
            </div>
          </div>
          <p>{t('instance-profile-duplicate-note', sourceName)}</p>
          <p role="status">{status}</p>
          {alert !== null && <p role="alert">{alert.content}</p>}
          {alert?.signIn === true && (
            <button type="button" className="secondary" onClick={onSignIn}>
              {t('session-sign-in')}
            </button>
          )}
          <div className="save-actions">
            <button
              type="submit"
              id={`${rowDomId}-copy-button`}
              className="primary"
              aria-disabled={busy || undefined}
            >
              {t('instance-profile-duplicate-button')}
            </button>
            <button
              type="button"
              className="secondary"
              aria-disabled={busy || undefined}
              onClick={onCancel}
            >
              {t('create-cancel')}
            </button>
          </div>
        </form>
      </td>
    </tr>
  )
}

/** The value of the name field, read by its id (the form is uncontrolled, so a
 *  refused name stays where the user left it). */
function nameValue(nameId: string): string {
  const field = document.getElementById(nameId) as HTMLInputElement | null
  return field?.value ?? ''
}
