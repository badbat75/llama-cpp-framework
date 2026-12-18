// The form Add another Shadow opens after a row (brief 88, slice 88b, criteria
// 88.12 to 88.17): the name the new Shadow is served under, asked here and
// prefilled, and the note of what the copy takes from the row. The write and its
// refusals are the instance profile page's (`ModelSection` in
// InstanceProfilePage.tsx).
import { useEffect } from 'react'
import { FieldError, Hint } from './Field.tsx'
import { t } from './strings.ts'
import { revealForm } from './revealForm.ts'

/** The form a row's Add another Shadow opens after the row (88.13): its heading
 *  names the model the row serves, the name field is prefilled and focused with
 *  its text selected, the note says what the Shadow takes from the row, and Add
 *  Shadow and Cancel sit under it. The status line and the alert are the page's
 *  words; `error` is the words under the name field. `rowDomId` is the row's id. */
export function AnotherRow({
  rowDomId,
  original,
  source,
  prefill,
  busy,
  status,
  error,
  alert,
  onAdd,
  onCancel,
  onSignIn,
}: {
  rowDomId: string
  /** The name of the model the row serves (its original). */
  original: string
  /** The name of the row the Shadow takes its settings from. */
  source: string
  /** The name the field opens with. */
  prefill: string
  /** A write runs: the buttons are aria-disabled. */
  busy: boolean
  status: string
  /** The words under the name field ('' when none). */
  error: string
  /** The form's alert, and whether a Sign in belongs to it. */
  alert: { text: string; signIn: boolean } | null
  onAdd: (name: string) => void
  onCancel: () => void
  onSignIn: () => void
}) {
  const titleId = `${rowDomId}-another-title`
  const nameId = `${rowDomId}-another-name`
  const hintId = `${rowDomId}-another-hint`
  const errorId = `${rowDomId}-another-error`
  // The field opens focused, its text selected (88.13); the form is mounted per
  // opening, so this runs once per opening.
  useEffect(() => {
    const field = document.getElementById(nameId) as HTMLInputElement | null
    field?.focus()
    field?.select()
    revealForm(document.getElementById(titleId)?.closest('form') ?? null)
  }, [nameId, titleId])
  return (
    <tr className="confirm-row">
      <td colSpan={5}>
        <form
          className="form-in-place"
          aria-labelledby={titleId}
          onSubmit={(e) => {
            e.preventDefault()
            onAdd(nameValue(nameId))
          }}
          onKeyDown={(e) => {
            // Escape closes the form, as Cancel does; not while a write runs.
            if (e.key === 'Escape' && !busy) onCancel()
          }}
        >
          <h3 id={titleId} className="shadow-another-title">
            {t('instance-profile-shadow-another-title', original)}
          </h3>
          <div className="field">
            <div className="field-label">
              <label htmlFor={nameId}>
                {t('instance-profile-shadow-name')}
              </label>
            </div>
            <div className="field-control">
              <input
                id={nameId}
                type="text"
                className="mono"
                spellCheck={false}
                autoComplete="off"
                defaultValue={prefill}
                aria-invalid={error === '' ? undefined : true}
                aria-describedby={
                  error === '' ? hintId : `${hintId} ${errorId}`
                }
              />
              <Hint
                id={hintId}
                text={t('instance-profile-shadow-name-hint')}
                open
              />
              {error !== '' && <FieldError id={errorId} text={error} alert />}
            </div>
          </div>
          <p>{t('instance-profile-shadow-another-note', original, source)}</p>
          <p role="status">{status}</p>
          {alert !== null && <p role="alert">{alert.text}</p>}
          {alert?.signIn === true && (
            <button type="button" className="secondary" onClick={onSignIn}>
              {t('session-sign-in')}
            </button>
          )}
          <div className="save-actions">
            <button
              type="submit"
              id={`${rowDomId}-another-button`}
              className="primary"
              aria-disabled={busy || undefined}
            >
              {t('instance-profile-shadow-another-button')}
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

/** The value of the name field, read by its id (the field is uncontrolled, so a
 *  refused name stays where the user left it). */
function nameValue(nameId: string): string {
  const field = document.getElementById(nameId) as HTMLInputElement | null
  return field?.value ?? ''
}
