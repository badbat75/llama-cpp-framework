// The Engine choice of the two pool creates that ask for it (brief 98.3, 98.4):
// one native radio per engine the node runs, in the store's order, and the line
// that says the engines could not be read (98.2) with its Read again. The fieldset
// is the Start from picker's shape (StartFrom.tsx).
import { ReadAgain } from './ReadAgain.tsx'
import { t } from './strings.ts'
import { engineName } from './engines.ts'

/** The fieldset of one radio per engine, right after Name. */
export function EngineRadios({
  id,
  ids,
  engine,
  onEngine,
  note,
}: {
  /** The form's id: the radios share one name, and the ids hang off it. */
  id: string
  /** The engine ids offered, in order. */
  ids: string[]
  engine: string
  onEngine: (engine: string) => void
  /** A hint drawn after the radios, naming the fieldset's description (107.17). */
  note?: string | undefined
}) {
  return (
    <fieldset
      className="field"
      aria-labelledby={`${id}-engine-label`}
      {...(note === undefined
        ? {}
        : { 'aria-describedby': `${id}-engine-note` })}
    >
      <legend>
        <span className="field-label" id={`${id}-engine-label`}>
          {t('create-engine')}
        </span>
      </legend>
      <div className="field-control radio-list">
        {ids.map((one, n) => (
          <label key={one} htmlFor={`${id}-engine-${n}`}>
            <input
              id={`${id}-engine-${n}`}
              type="radio"
              name={`${id}-engine`}
              checked={engine === one}
              onChange={() => onEngine(one)}
            />
            {engineName(one)}
          </label>
        ))}
        {note !== undefined && (
          <p className="field-hint" id={`${id}-engine-note`}>
            {note}
          </p>
        )}
      </div>
    </fieldset>
  )
}

/** The line that says the engines could not be read, with Read again (98.2). */
export function EnginesUnread({ onRead }: { onRead: () => Promise<boolean> }) {
  return (
    <div>
      <p className="muted">{t('engines-unread')}</p>
      <ReadAgain onRead={() => onRead().then(() => undefined)} />
    </div>
  )
}
