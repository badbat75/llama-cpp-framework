// The "Start from" choice of a create form and its copy select (fe/briefs/
// 26-instance-profiles.md, CP.1 and CP.2), as the New model profile form has it
// (brief 22 C): a fieldset of two native radios, the copy radio only when the
// pool holds a profile to copy, and the select of that pool. Switching moves no
// focus and keeps what each choice holds: the form keeps the choices' state, and
// the select of the choice that is not checked stays mounted behind `hidden`.
// Every text is a strings key of the caller's.
import { useState } from 'react'
import { FieldError, Hint, HintToggle } from './Field.tsx'
import { t } from './strings.ts'

export type Source = 'first' | 'copy'

/** The fieldset of the two radios, right after Name. */
export function StartFromRadios({
  id,
  source,
  onSource,
  firstLabel,
  copyLabel,
  showCopy,
}: {
  /** The form's id: the radios share one name. */
  id: string
  source: Source
  onSource: (source: Source) => void
  firstLabel: string
  copyLabel: string
  /** The pool holds at least one profile to copy. */
  showCopy: boolean
}) {
  return (
    <fieldset className="field">
      <legend className="field-label">{t('model-profile-start-from')}</legend>
      <div className="field-control">
        <label htmlFor={`${id}-first-radio`}>
          <input
            id={`${id}-first-radio`}
            type="radio"
            name={`${id}-source`}
            checked={source === 'first'}
            onChange={() => onSource('first')}
          />
          {firstLabel}
        </label>
        {showCopy && (
          <label htmlFor={`${id}-copy-radio`}>
            <input
              id={`${id}-copy-radio`}
              type="radio"
              name={`${id}-source`}
              checked={source === 'copy'}
              onChange={() => onSource('copy')}
            />
            {copyLabel}
          </label>
        )}
      </div>
    </fieldset>
  )
}

/** The copy select: its label with the About toggle of its hint, the choose
 * option and the pool's ids, and the refusal's text under it. */
export function CopyField({
  id,
  label,
  hint,
  choose,
  ids,
  value,
  error,
  hidden,
  onValue,
}: {
  id: string
  label: string
  hint: string
  choose: string
  ids: string[]
  value: string
  /** The check's or the refusal's text under the select, when there is one. */
  error: string | undefined
  /** The copy choice is not the checked one: the field stays mounted. */
  hidden: boolean
  onValue: (value: string) => void
}) {
  const [open, setOpen] = useState(false)
  const hintId = `${id}-hint`
  return (
    <div className="field" hidden={hidden}>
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
        <select
          id={id}
          value={value}
          aria-invalid={error === undefined ? undefined : true}
          aria-describedby={
            error === undefined ? hintId : `${hintId} ${id}-error`
          }
          onChange={(e) => onValue(e.target.value)}
        >
          <option value="">{choose}</option>
          {ids.map((one) => (
            <option key={one} value={one}>
              {one}
            </option>
          ))}
        </select>
      </div>
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
    </div>
  )
}
