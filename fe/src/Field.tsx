// The Field of fe/DESIGN.md, section 5.2: one setting, its label with an
// About toggle that reveals the hint, the control, then the hint and the
// error. The form owns the values; a field only shows them and reports
// changes. Each field's elements take their ids from `id`: the main control
// `<id>-control`, the default box `<id>-box`, the rows `<id>-row-<n>`.
import {
  createContext,
  Fragment,
  useContext,
  useState,
  type AriaAttributes,
  type ReactNode,
} from 'react'
import { Icon } from './Icon.tsx'
import { t } from './strings.ts'

/** The line a key changed elsewhere shows, and the button that takes it (brief 41). */
export type ElsewhereProp = {
  id: string
  /** The fresh value as the file holds it, null when the key is gone. */
  value: string | null
  onUse: () => void
  /** The name the Use button carries, when it is not the line's field's (40 F.14). */
  label?: string
}

type Common = {
  id: string
  label: string
  hint: string
  /** The error shown under the control, when there is one. */
  error?: ReactNode
  /** A value longer than the control shows, repeated in full under it, after
   * the control and its unit and before the hint (the full-value line). Only a
   * read-only page passes it: an editable control can be scrolled. */
  full?: { id: string; text: string }
  /** The spelling a value of the file holds, under the control (the written-as
   * line). A read-only page passes it for a control that shows what the engine
   * does with the value instead of the spelling, as a checkbox and a select can
   * only do: unlike the full-value line it stays in the accessibility tree,
   * being the only place that spelling is read. */
  written?: { id: string; text: string }
  /** Changed and not saved (17 U17e): the field is marked, and each enabled
   * control names the changed text last in its description. */
  changed?: boolean
  /** Brief 41 (F1.6): the key changed elsewhere since the page read it, the
   * fresh value (`text`) and the button that takes it (`onUse`). The line's id
   * is named by the enabled controls after the changed text. */
  elsewhere?: ElsewhereProp
}

/** What a control's accessibility tree names: in `aria-describedby` the unit
 * first, then the unset note, then the error, then the written-as line, keeping
 * the ids already there and their order; `aria-invalid` only when there is an
 * error. The full-value line is named by no control, since the control already
 * exposes that value. A unit is a description (criterion 159): "Cache RAM, edit
 * text, MiB" is read, so the unit element takes the id `<field id>-unit` and is
 * never named by `aria-hidden`. */
function describes(
  id: string,
  parts: {
    error?: ReactNode
    unit?: string
    written?: string
    note?: string
    changed?: string
    hint?: string
    /** The error lines of other fields this control speaks for too (43 7). */
    extra?: string[]
    /** A section's note, named last of all, after the error and the clash line
     * (65 NS6c.2): the screen reader hears it after the value and any refusal. */
    sectionNote?: string
    /** The id of a ticked default's words, named first (108e). */
    words?: string
  } = {},
) {
  const ids: string[] = []
  if (parts.words !== undefined) ids.push(parts.words)
  if (parts.unit !== undefined) ids.push(parts.unit)
  if (parts.note !== undefined) ids.push(parts.note)
  if (parts.error !== undefined) ids.push(`${id}-error`)
  ids.push(...(parts.extra ?? []))
  if (parts.written !== undefined) ids.push(parts.written)
  if (parts.changed !== undefined) ids.push(parts.changed)
  if (parts.hint !== undefined) ids.push(parts.hint)
  if (parts.sectionNote !== undefined) ids.push(parts.sectionNote)
  return ids.length === 0
    ? {}
    : {
        ...(parts.error === undefined ? {} : { 'aria-invalid': true }),
        'aria-describedby': ids.join(' '),
      }
}

/** The class of a field: `changed` while it holds an edit not saved (17 U17e). */
export function fieldClass(changed?: boolean): string {
  return changed === true ? 'field changed' : 'field'
}

/** The hidden text a changed field's controls describe themselves with, last
 * (17 U17e.2): read on focus, never announced while typing. */
export function ChangedText({ id }: { id: string }) {
  return (
    <span id={`${id}-changed`} className="visually-hidden">
      {t('field-changed')}
    </span>
  )
}

/** The ids a field's controls name last in their description: the changed text
 * while the field is changed (17 U17e), the elsewhere line (brief 41) whenever
 * the control is enabled, and both together when it is changed and clashes
 * (55 NS4c.9). None on a disabled control, which takes no focus (17 U17e). */
function changedOf(
  id: string,
  changed?: boolean,
  disabled?: boolean,
  elsewhere?: string,
): string | undefined {
  if (disabled === true) return undefined
  const ids = [
    changed === true ? `${id}-changed` : undefined,
    elsewhere,
  ].filter((one) => one !== undefined)
  return ids.length === 0 ? undefined : ids.join(' ')
}

/** The fresh value inside the line's sentence, in the monospace of Value lists.
 * 80.4a: the value breaks after its separators, `/`, `-`, `_` and `=`: a `<wbr>`
 * after each makes the segments between them the break units, and the span's
 * `overflow-wrap: anywhere` stays the fallback that breaks inside a segment
 * longer than the line. The hints are break hints only, not announced, so the
 * value reads as one run of text as before. */
const BREAK_AFTER = /[/=_-]/

function ElsewhereValue({ value }: { value: string }) {
  const [before, after] = t('field-changed-elsewhere', '{0}').split('{0}')
  return (
    <>
      {before}
      <span className="mono">
        {value
          .split(/([/_=-])/)
          .filter((part) => part !== '')
          .map((part, at) => (
            <Fragment key={at}>
              {part}
              {BREAK_AFTER.test(part) ? <wbr /> : null}
            </Fragment>
          ))}
      </span>
      {after}
    </>
  )
}

/** The line a key changed elsewhere shows under its control (brief 41, F1.6),
 * then the button that takes the fresh value. Text, not an error. */
export function ElsewhereLine({
  label,
  elsewhere,
  className,
}: {
  label: string
  elsewhere: ElsewhereProp
  /** An extra class for the line, such as `after-radios` in a radio group. */
  className?: string
}) {
  return (
    <>
      <p
        id={elsewhere.id}
        className={`field-elsewhere${className === undefined ? '' : ` ${className}`}`}
      >
        {elsewhere.value === null ? (
          t('field-changed-elsewhere-unset')
        ) : (
          <ElsewhereValue value={elsewhere.value} />
        )}
      </p>
      <button
        type="button"
        className="secondary field-elsewhere-use"
        aria-label={t('field-use-elsewhere-for', elsewhere.label ?? label)}
        onClick={elsewhere.onUse}
      >
        {t('field-use-elsewhere')}
      </button>
    </>
  )
}

/** The About button after the label; its name carries the label. */
export function HintToggle({
  label,
  open,
  hintId,
  onToggle,
}: {
  label: string
  open: boolean
  hintId: string
  onToggle: () => void
}) {
  return (
    <button
      type="button"
      className="about"
      aria-expanded={open}
      aria-controls={hintId}
      onClick={onToggle}
    >
      {t('field-about')} <span className="visually-hidden">{label}</span>
    </button>
  )
}

/** The hint, one paragraph per line of its text. */
export function Hint({
  id,
  text,
  open,
}: {
  id: string
  text: string
  open: boolean
}) {
  return (
    <div id={id} className="field-hint" hidden={!open}>
      {text.split('\n').map((line, i) => (
        <p key={i}>{line}</p>
      ))}
    </div>
  )
}

/** The full-value line: the value as the reply has it, under the control. The
 * control already exposes it, so it is hidden from assistive technology and
 * named by no `aria-describedby`. It is a paragraph, so it takes no tab stop. */
function FullValue({ id, text }: { id: string; text: string }) {
  return (
    <p id={id} className="full-value" aria-hidden="true">
      {text}
    </p>
  )
}

/** The written-as line: the value as the file writes it, under the control,
 * styled as the full-value line. Not `aria-hidden`, since the control does not
 * expose the spelling. It is a paragraph, so it takes no tab stop. */
function WrittenValue({ id, text }: { id: string; text: string }) {
  return (
    <p id={id} className="full-value">
      {text}
    </p>
  )
}

/** The unset line: what the control's default state means, under the control,
 * as muted text in the flow (brief 25 GT5b.1, the review's D1). A native select
 * cannot wrap it, so it sits outside the control and shows only while the
 * control is at that state; the control names it as its description. It is a
 * paragraph, so it takes no tab stop, and no live role, being a description and
 * not an announcement. */
export function UnsetNote({ id, text }: { id: string; text: string }) {
  return (
    <p id={id} className="field-hint">
      {text}
    </p>
  )
}

/** A field of one control named by its label, `<id>-control`. */
function LabelField({
  id,
  label,
  hint,
  error,
  full,
  written,
  changed,
  elsewhere,
  note,
  children,
}: Common & { children: ReactNode; note?: { id: string; text: string } }) {
  const [open, setOpen] = useState(false)
  return (
    <div className={fieldClass(changed)}>
      <div className="field-label">
        <label htmlFor={`${id}-control`}>{label}</label>
        <HintToggle
          label={label}
          open={open}
          hintId={`${id}-hint`}
          onToggle={() => setOpen((o) => !o)}
        />
      </div>
      <div className="field-control">{children}</div>
      {note !== undefined && <UnsetNote id={note.id} text={note.text} />}
      {full !== undefined && <FullValue id={full.id} text={full.text} />}
      {written !== undefined && (
        <WrittenValue id={written.id} text={written.text} />
      )}
      <Hint id={`${id}-hint`} text={hint} open={open} />
      {elsewhere !== undefined && (
        <ElsewhereLine label={label} elsewhere={elsewhere} />
      )}
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
      {changed === true && <ChangedText id={id} />}
    </div>
  )
}

/**
 * A field of several controls, or a checkbox with its own text: a group named
 * by the label, `<id>-label`, which also names the main text input.
 */
export function GroupField({
  id,
  label,
  hint,
  error,
  errorAlert,
  full,
  written,
  changed,
  elsewhere,
  after,
  children,
}: Omit<Common, 'hint'> & {
  hint?: string
  /** The error is the page's alert too, for a refusal the control names
   * (FieldError's `alert`, 55 NS4c.4). */
  errorAlert?: boolean
  /** The page's own lines after the error, inside the fieldset (55 NS4c.2:
   * the notes, the Save button and the status of a section that saves). */
  after?: ReactNode
  children: ReactNode
}) {
  const [open, setOpen] = useState(false)
  return (
    <fieldset className={fieldClass(changed)} aria-labelledby={`${id}-label`}>
      <legend>
        <span className="field-label">
          <span id={`${id}-label`}>{label}</span>
          {hint !== undefined && (
            <HintToggle
              label={label}
              open={open}
              hintId={`${id}-hint`}
              onToggle={() => setOpen((o) => !o)}
            />
          )}
        </span>
      </legend>
      <div className="field-control">{children}</div>
      {full !== undefined && <FullValue id={full.id} text={full.text} />}
      {written !== undefined && (
        <WrittenValue id={written.id} text={written.text} />
      )}
      {hint !== undefined && <Hint id={`${id}-hint`} text={hint} open={open} />}
      {elsewhere !== undefined && (
        <ElsewhereLine label={label} elsewhere={elsewhere} />
      )}
      {error !== undefined && (
        <FieldError id={`${id}-error`} text={error} alert={errorAlert} />
      )}
      {after}
      {changed === true && <ChangedText id={id} />}
    </fieldset>
  )
}

/** Every control drawn under it is disabled (brief 98.10: a profile whose engine
 * is not installed keeps its fields to read). */
export const FieldsOff = createContext(false)

/** The `disabled` a control draws: its own, or the form's off (98.10). */
export function useFieldsOff(disabled: boolean | undefined): boolean {
  const off = useContext(FieldsOff)
  return disabled === true || off
}

/** A checkbox with its text. */
export function Check({
  id,
  text,
  checked,
  disabled: disabledProp,
  inactive,
  onChange,
  aria,
}: {
  id: string
  text: string
  checked: boolean
  /** Omitted: the control is enabled. */
  disabled?: boolean
  /** aria-disabled: focusable, the caller ignores changes. */
  inactive?: boolean
  onChange: (checked: boolean) => void
  aria?: AriaAttributes
}) {
  const disabled = useFieldsOff(disabledProp)
  return (
    <label className="check">
      <input
        id={id}
        type="checkbox"
        checked={checked}
        disabled={disabled}
        aria-disabled={inactive || undefined}
        onChange={(e) => onChange(e.target.checked)}
        {...aria}
      />
      {text}
    </label>
  )
}

/** The range of the slider a number field takes beside its text input (brief 19,
 * 19 G.13), as the caller's key takes it: the model file's layer count is the
 * top, and the key's own words say the top too. */
export type FieldRange = {
  /** The slider's `max`: every layer of the model file. */
  max: number
  /** What the slider reads while the default box is ticked, and the value it
   * sits at before it has read a number: the top for a key whose default is
   * every layer, 0 for one whose default is none. */
  atDefault: number
  /** The words the key's text takes for the top of the range (`auto`, `all`). A
   * negative number says the same, so it reads as the top with them; a key
   * without words reads one as 0. */
  words?: string[]
  /** Where the slider sits before it has read a number, when that is not
   * `atDefault` (the expert cache's `auto` parks it at the middle). */
  idle?: number
  /** A text that parks the slider: disabled, where it was (`auto`). */
  park?: string
  /** What the slider says as its value text, by the state it is in: ticked
   * (the default), parked, or holding a number. Absent: the layers' words. */
  valueText?: (value: number, state: 'default' | 'parked' | 'number') => string
  /** Draws the range's two ends beside the slider, hidden from assistive
   * technology (the slider exposes them). */
  ends?: boolean
}

/** The number the slider reads from the field's text (19 G.13): the ticked box
 * is `atDefault`; one of the key's words, and a negative number with them, is
 * the top of the range; a whole number is clamped into it; any other text
 * (empty, `x`) leaves the slider at `last`, the number it read last. */
function rangeValue(
  text: string,
  ticked: boolean,
  range: FieldRange,
  last: number,
): number {
  if (ticked) return range.atDefault
  const s = text.trim()
  if (range.words?.includes(s)) return range.max
  if (!/^[+-]?\d+$/.test(s)) return last
  const n = Number(s)
  if (n < 0) return range.words === undefined ? 0 : range.max
  return Math.min(n, range.max)
}

/**
 * A default box (`default`, `auto`) before a text input: ticked, the input is
 * disabled and shows `text`, the default the API gave or nothing. With `range`,
 * a slider of that range sits after the input, in the same control row: it reads
 * the text and, moved, writes its value as the text (19 G.13).
 */
export function DefaultBoxField({
  id,
  label,
  hint,
  error,
  errorAlert,
  full,
  changed,
  box,
  ticked,
  text,
  numeric = false,
  decimal = false,
  narrow = false,
  words,
  unit,
  range,
  disabled: disabledProp,
  elsewhere,
  after,
  sectionNoteId,
  onTick,
  onText,
}: Omit<Common, 'hint'> & {
  hint?: string
  box: string
  ticked: boolean
  text: string
  numeric?: boolean
  /** A decimal keyboard (a fraction). */
  decimal?: boolean
  /** The number width without the numeric keyboard (a text that may be a word). */
  narrow?: boolean
  /** The default as words, drawn in a muted span in the control's place while ticked; display only. */
  words?: string
  unit?: string
  /** Omitted: the field has no slider. */
  range?: FieldRange
  /** Omitted: the box is enabled and the input follows it. */
  disabled?: boolean
  /** The error is the page's alert too (GroupField's `errorAlert`). */
  errorAlert?: boolean
  /** The page's own lines after the error, inside the fieldset
   * (GroupField's `after`). */
  after?: ReactNode
  /** The id of a section note rendered in `after`, named by the box and the
   * input last of all, after the error and the clash line (65 NS6c.2). */
  sectionNoteId?: string
  onTick: (ticked: boolean) => void
  onText: (text: string) => void
}) {
  const disabled = useFieldsOff(disabledProp)
  const unitId = unit === undefined ? undefined : `${id}-unit`
  // Ticked default words are text in the input's place, display only (108e).
  const wordsShown = ticked && words !== undefined
  const wordsId = `${id}-control-default`
  // 19 G.13: the number the slider read last, so a text that is no number
  // leaves it where it stands. Kept as the field renders, the way the GPU row
  // keeps what is typed (19 G.7): the slider never moves on its own.
  const [last, setLast] = useState(range?.idle ?? range?.atDefault ?? 0)
  const parked =
    range?.park !== undefined && !ticked && text.trim() === range.park
  const value = range === undefined ? 0 : rangeValue(text, ticked, range, last)
  if (range !== undefined && value !== last) setLast(value)
  const slider =
    range === undefined ? null : (
      <input
        type="range"
        id={`${id}-slider`}
        aria-labelledby={`${id}-label`}
        min={0}
        max={range.max}
        step={1}
        value={value}
        disabled={disabled || ticked || parked}
        aria-valuetext={
          range.valueText === undefined
            ? t('model-profile-layers-value', `${value}`, `${range.max}`)
            : range.valueText(
                value,
                ticked ? 'default' : parked ? 'parked' : 'number',
              )
        }
        aria-describedby={changedOf(id, changed, disabled || ticked)}
        onChange={(e) => onText(e.target.value)}
      />
    )
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      errorAlert={errorAlert}
      full={full}
      changed={changed}
      elsewhere={elsewhere}
      after={after}
    >
      <Check
        id={`${id}-box`}
        text={box}
        checked={ticked}
        disabled={disabled}
        onChange={onTick}
        aria={describes(id, {
          // DESIGN 5.2 (ruled 2026-12-11): the box takes the marks only while
          // it is ticked AND enabled, the input disabled beneath it then (55
          // NS4c.7, 65 NS6c.5); a disabled box carries none, the marks staying
          // on the field's input.
          error:
            ticked && (disabled !== true || wordsShown) ? error : undefined,
          changed: changedOf(id, changed, disabled, elsewhere?.id),
          sectionNote: sectionNoteId,
          words: wordsShown ? wordsId : undefined,
        })}
      />
      {wordsShown ? (
        <span id={wordsId} className="default-words">
          {words}
        </span>
      ) : (
        <input
          id={`${id}-control`}
          type="text"
          className={numeric || narrow ? 'number' : 'mono'}
          inputMode={numeric ? 'numeric' : decimal ? 'decimal' : undefined}
          aria-labelledby={`${id}-label`}
          value={text}
          disabled={disabled || ticked}
          onChange={(e) => onText(e.target.value)}
          {...describes(id, {
            // DESIGN 5.2 (ruled 2026-12-11): the input takes the marks whenever
            // the box does not, the box disabled too: its marks stay on the
            // input, still exposed while disabled.
            error: !ticked || disabled === true ? error : undefined,
            unit: unitId,
            changed: changedOf(id, changed, disabled || ticked, elsewhere?.id),
            sectionNote: sectionNoteId,
          })}
        />
      )}
      {range === undefined ? null : range.ends === true ? (
        <span className="range-track">
          <span className="muted" aria-hidden="true">
            0
          </span>
          {slider}
          <span className="muted" aria-hidden="true">
            {range.max}
          </span>
        </span>
      ) : (
        slider
      )}
      {unit !== undefined && (
        <span id={unitId} className="unit">
          {unit}
        </span>
      )}
    </GroupField>
  )
}

/**
 * A default box (brief 108) before a select: ticked, the select is disabled and
 * shows `known`, the default the row knows, else an empty option; the options
 * stay listed. Unticked it is enabled, with no empty option.
 */
export function DefaultBoxSelect({
  id,
  label,
  hint,
  error,
  changed,
  full,
  written,
  elsewhere,
  box,
  ticked,
  value,
  known,
  options,
  note,
  notice,
  emptyText,
  disabled: disabledProp,
  onTick,
  onChange,
}: Omit<Common, 'hint'> & {
  hint?: string
  box: string
  ticked: boolean
  /** The value the select holds while unticked. */
  value: string
  /** The default the row shows while ticked: omitted, an empty option. */
  known?: string
  options: { value: string; text: string }[]
  /** The words the unset state means, under the select while it is ticked. */
  note?: { id: string; text: string }
  /** A line under the select, shown ticked or not, named by the select (the
   * shape's refusal, brief 109s). */
  notice?: { id: string; text: string }
  /** The words of the empty option the ticked select shows (108d). */
  emptyText?: string
  /** Omitted: the box is enabled and the select follows it. */
  disabled?: boolean
  onTick: (ticked: boolean) => void
  onChange: (value: string) => void
}) {
  const disabled = useFieldsOff(disabledProp)
  const shown = ticked ? (known ?? '') : value
  const noteShown = ticked ? note : undefined
  // A value the file holds that no option names stays visible, as written, as
  // the last option (DESIGN "Select").
  const listed =
    ticked || value === '' || options.some((o) => o.value === value)
      ? options
      : [...options, { value, text: value }]
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      full={full}
      written={written}
      changed={changed}
      elsewhere={elsewhere}
      after={
        noteShown === undefined && notice === undefined ? undefined : (
          <>
            {noteShown !== undefined && (
              <UnsetNote id={noteShown.id} text={noteShown.text} />
            )}
            {notice !== undefined && (
              <UnsetNote id={notice.id} text={notice.text} />
            )}
          </>
        )
      }
    >
      <Check
        id={`${id}-box`}
        text={box}
        checked={ticked}
        disabled={disabled}
        onChange={onTick}
        aria={describes(id, {
          error: ticked && disabled !== true ? error : undefined,
          changed: changedOf(id, changed, disabled, elsewhere?.id),
        })}
      />
      <select
        id={`${id}-control`}
        aria-labelledby={`${id}-label`}
        value={shown}
        disabled={disabled || ticked}
        onChange={(e) => onChange(e.target.value)}
        {...describes(id, {
          error: !ticked || disabled === true ? error : undefined,
          note: noteShown?.id,
          extra: notice === undefined ? undefined : [notice.id],
          written: written?.id,
          changed: changedOf(id, changed, disabled || ticked, elsewhere?.id),
        })}
      >
        {ticked && known === undefined && <option value="">{emptyText}</option>}
        {listed.map((o) => (
          <option key={o.value} value={o.value}>
            {o.text}
          </option>
        ))}
      </select>
    </GroupField>
  )
}

/**
 * A secret: a `No key` box, the masked input and a Show toggle. Ticked, the
 * input and Show are disabled (5.3), since there is nothing to show.
 */
export function SecretField({
  id,
  label,
  hint,
  error,
  changed,
  box,
  ticked,
  value,
  onTick,
  onText,
}: Common & {
  box: string
  ticked: boolean
  value: string
  onTick: (ticked: boolean) => void
  onText: (text: string) => void
}) {
  const [shown, setShown] = useState(false)
  const off = useContext(FieldsOff)
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      changed={changed}
    >
      <Check
        id={`${id}-box`}
        text={box}
        checked={ticked}
        onChange={onTick}
        aria={describes(id, { changed: changedOf(id, changed) })}
      />
      <input
        id={`${id}-control`}
        type={shown ? 'text' : 'password'}
        className="mono"
        autoComplete="off"
        aria-labelledby={`${id}-label`}
        value={value}
        disabled={ticked || off}
        onChange={(e) => onText(e.target.value)}
        {...describes(id, {
          error,
          changed: changedOf(id, changed, ticked),
        })}
      />
      <button
        type="button"
        className="secondary"
        aria-pressed={shown}
        disabled={ticked || off}
        onClick={() => setShown((s) => !s)}
      >
        {t('field-show')}
      </button>
    </GroupField>
  )
}

/** A switch: one checkbox with its own text, then `children` if any. */
export function CheckboxField({
  id,
  label,
  hint,
  error,
  written,
  changed,
  elsewhere,
  toggle,
  checked,
  disabled: disabledProp,
  inactive,
  hinted,
  note,
  controls,
  extraErrors,
  onChange,
  children,
}: Omit<Common, 'hint'> & {
  /** Absent: the switch has no About (43 1.1, 1.2). */
  hint?: string
  toggle: string
  checked: boolean
  /** The hint is the box's description too (42 NG.5: an In use box). */
  hinted?: boolean
  /** A line of the page the switch's description names first (43 1.3). */
  note?: string
  /** The panel the switch shows or hides, and whether it is shown (43 1.4). */
  controls?: { id: string; open: boolean }
  /** The error lines of fields the switch speaks for, named after its own (43 1.7). */
  extraErrors?: string[]
  /** Omitted: the switch is enabled. */
  disabled?: boolean
  inactive?: boolean
  onChange: (checked: boolean) => void
  children?: ReactNode
}) {
  const disabled = useFieldsOff(disabledProp)
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      written={written}
      changed={changed}
      elsewhere={elsewhere}
    >
      <Check
        id={`${id}-control`}
        text={toggle}
        checked={checked}
        disabled={disabled}
        inactive={inactive}
        onChange={onChange}
        aria={{
          ...describes(id, {
            error,
            note,
            extra: extraErrors,
            written: written?.id,
            changed: changedOf(id, changed, disabled, elsewhere?.id),
            hint: hinted === true ? `${id}-hint` : undefined,
          }),
          ...(controls === undefined
            ? {}
            : { 'aria-expanded': controls.open, 'aria-controls': controls.id }),
        }}
      />
      {children}
    </GroupField>
  )
}

/** A path: a text input, the placeholder saying what an empty one means. The
 * text is typed by hand, so nothing spells, capitalizes, autocorrects it or
 * offers a value for it. The label is tied to the input, on a read-only page
 * and on a form alike. */
export function TextField({
  id,
  label,
  hint,
  error,
  full,
  changed,
  value,
  placeholder,
  unit,
  disabled: disabledProp,
  elsewhere,
  decimal,
  note,
  noteId,
  onChange,
  onApply,
}: Common & {
  value: string
  placeholder: string
  /** The literal unit after the input (5.2), where the caller gives one. */
  unit?: string
  /** Omitted: the input is enabled. */
  disabled?: boolean
  /** Brief 94: a decimal keyboard, for a fraction. */
  decimal?: boolean
  /** Brief 94: a note drawn after the input, which describes it last of all. */
  note?: ReactNode
  noteId?: string
  onChange: (value: string) => void
  /** Omitted: every change applies the text, as the other fields do. Where it
   * is given the text is a draft of its own: Enter and the focus leaving apply
   * it (21 T.10's Rules as text). */
  onApply?: () => void
}) {
  const disabled = useFieldsOff(disabledProp)
  const unitId = unit === undefined ? undefined : `${id}-unit`
  return (
    <LabelField
      id={id}
      label={label}
      hint={hint}
      error={error}
      full={full}
      changed={changed}
      elsewhere={elsewhere}
    >
      <input
        id={`${id}-control`}
        type="text"
        className="mono"
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        autoComplete="off"
        value={value}
        placeholder={placeholder}
        disabled={disabled}
        inputMode={decimal ? 'decimal' : undefined}
        onChange={(e) => onChange(e.target.value)}
        onKeyDown={(e) => {
          if (e.key === 'Enter' && onApply !== undefined) onApply()
        }}
        onBlur={onApply}
        {...describes(id, {
          error,
          unit: unitId,
          changed: changedOf(id, changed, disabled, elsewhere?.id),
          sectionNote: noteId,
        })}
      />
      {unit !== undefined && (
        <span id={unitId} className="unit">
          {unit}
        </span>
      )}
      {note}
    </LabelField>
  )
}

/** A native select. `note` is the unset line of 25 GT5b.1: the caller passes it
 * only while the select is at the state an absent key shows, and the select
 * names it as its description. */
export function SelectField({
  id,
  label,
  hint,
  error,
  full,
  written,
  changed,
  note,
  elsewhere,
  options,
  value,
  disabled: disabledProp,
  onChange,
}: Common & {
  options: { value: string; text: string }[]
  value: string
  /** Omitted: the select is enabled. */
  disabled?: boolean
  note?: { id: string; text: string }
  /** `picked` is false when the change left the select with no selected
   * option: the value is not in its list, so it is not a pick the control
   * holds. A page that shows the value it lists (as an extra option) never
   * sees a false, only a value set from outside the list. */
  onChange: (value: string, picked: boolean) => void
}) {
  const disabled = useFieldsOff(disabledProp)
  return (
    <LabelField
      id={id}
      label={label}
      hint={hint}
      error={error}
      full={full}
      written={written}
      changed={changed}
      elsewhere={elsewhere}
      note={note}
    >
      <select
        id={`${id}-control`}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value, e.target.selectedIndex >= 0)}
        {...describes(id, {
          error,
          written: written?.id,
          note: note?.id,
          changed: changedOf(id, changed, disabled, elsewhere?.id),
        })}
      >
        {options.map((o) => (
          <option key={o.value} value={o.value}>
            {o.text}
          </option>
        ))}
      </select>
    </LabelField>
  )
}

/** A field's error: under its control, an icon with no text of its own first.
 *  The icon is the shared one (08-hearth-h8-icons.md H8b.6), so the error is
 *  drawn like every other icon and takes the error's colour from the text.
 *  `alert` makes it the page's alert too, for a refusal the control names: the
 *  words are read once, by the control that they describe. */
export function FieldError({
  id,
  text,
  alert,
}: {
  id: string
  text: ReactNode
  alert?: boolean
}) {
  return (
    <p
      id={id}
      className="field-error"
      role={alert === true ? 'alert' : undefined}
    >
      <Icon name="circle-alert" />
      {text}
    </p>
  )
}
