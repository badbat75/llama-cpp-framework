// Focus helpers of the two form pages, the model profile page and the instance
// profile's model entry page: where a refusal or a failed check puts the focus
// (the control of a field, the GPUs fieldset's checkboxes and weights), and
// `applied`, the values a save leaves behind. `focusMarked` (the Tensor card's
// marked control) and `gpuBlockNumber` are the entry page's own, kept here with
// the rest of the GPU and Tensor helpers. They read the controls on screen by
// id, so they hold no page state.
import {
  fieldId,
  unlockControl,
  type CardFields,
  type CheckboxRow,
  type NumberRow,
  type TextRow,
} from './ModelProfileCards.tsx'
import { otControlElementId } from './TensorPlacement.tsx'

/** The values of the read with the sent keys applied: a key sent as `null` is
 * gone, and the rest stay as the read gave them. */
export function applied(
  values: Record<string, string>,
  sent: Record<string, string | null>,
): Record<string, string> {
  const next = { ...values }
  for (const [key, value] of Object.entries(sent)) {
    if (value === null) delete next[key]
    else next[key] = value
  }
  return next
}

/** The control with the given id, when this page renders it. */
export function controlWithId(
  id: string,
): HTMLInputElement | HTMLSelectElement | null {
  const control = document.getElementById(id)
  return control instanceof HTMLInputElement ||
    control instanceof HTMLSelectElement
    ? control
    : null
}

/** The GPUs fieldset's checkboxes, in the order they are on screen. */
export function gpuBoxes(onlyChecked: boolean): HTMLInputElement[] {
  return [
    ...document.querySelectorAll<HTMLInputElement>('input[data-gpu-box]'),
  ].filter((box) => !onlyChecked || box.checked)
}

/** The weight fields that show, in the order they are on screen. */
export function gpuWeightFields(): HTMLInputElement[] {
  return [
    ...document.querySelectorAll<HTMLInputElement>('input[data-gpu-weight]'),
  ]
}

/** The controls the field of a GPU key answers to, in the order the focus is
 * put on them: a checked checkbox for `device`; a marked weight field, then any
 * one, then a checked checkbox, then the split mode select, for `tensor-split`.
 * The fieldset has no control of the cards' kind, so the keys name it. */
export function gpuFieldControls(
  key: string,
): (HTMLInputElement | HTMLSelectElement)[] {
  if (key === 'device')
    return [...gpuBoxes(true), ...gpuBoxes(false)].slice(0, 1)
  if (key !== 'tensor-split') return []
  const marked = gpuWeightFields().filter(
    (input) => input.getAttribute('aria-invalid') === 'true',
  )
  const mode = controlWithId(`${fieldId('split-mode')}-control`)
  return [
    ...marked,
    ...gpuWeightFields(),
    ...gpuBoxes(true),
    ...(mode === null ? [] : [mode]),
  ]
}

/** The controls of the field a refusal names, in the order the focus is put on
 * them: the control, the box that ticks it on, and for the GPUs fieldset's two
 * keys, its checkboxes and weight fields. */
export function fieldControls(
  key: string,
): (HTMLInputElement | HTMLSelectElement)[] {
  const id = fieldId(key)
  const found = [
    controlWithId(`${id}-control`),
    controlWithId(`${id}-box`),
  ].filter((control) => control !== null)
  return found.length === 0 ? gpuFieldControls(key) : found
}

/** The control of the field a refusal names, when this page renders it. */
export function fieldControl(
  key: string,
): HTMLInputElement | HTMLSelectElement | null {
  return fieldControls(key)[0] ?? null
}

/** Puts the focus on the marked field's first enabled control: a disabled one
 * takes no focus, so with none the focus stays where it is. */
export function focusField(key: string) {
  for (const control of fieldControls(key)) {
    if (!control.disabled) {
      control.focus()
      return
    }
  }
}

/** Whether the field of a key can be worked on: its control is enabled, or the
 * box that ticks it on is. */
export function fieldTakesFocus(key: string): boolean {
  return fieldControls(key).some((control) => !control.disabled)
}

/** Puts the focus on the first control the page marked, in the order the
 * controls are on screen (21 T.11, 21 T.12). */
export function focusMarked(marks: Partial<Record<string, string>>) {
  const ids = new Set(Object.keys(marks).map(otControlElementId))
  for (const control of document.querySelectorAll<HTMLElement>(
    'input, select, textarea',
  ))
    if (ids.has(control.id)) {
      control.focus()
      return
    }
}

/** The id of the card whose rows hold `key` (23 K.6): the card a focus move has
 * to open first. The GPUs fieldset composes `tensor-split` with `device`, so
 * the two share the GPU card. */
export function cardIdOfKey(
  cards: CardFields[],
  key: string,
): string | undefined {
  const wanted = key === 'tensor-split' ? 'device' : key
  return cards.find((card) =>
    card.rows.some(
      (row) =>
        row.key === wanted ||
        (row.kind === 'group' && row.rows.some((one) => one.key === wanted)),
    ),
  )?.id
}

/** The rows a save checks: the kind `checkRows` answers. */
export type CheckedRow = NumberRow | TextRow | CheckboxRow

/** Puts the focus where a check of the save sends the user: the marked field's
 * control, and for a field a rule locks the control that rule follows. */
export function focusFailure(row: CheckedRow, locked: boolean) {
  if (locked) {
    const id = unlockControl(row)
    const control = id === undefined ? null : controlWithId(id)
    if (control !== null && !control.disabled) {
      control.focus()
      return
    }
  }
  focusField(row.key)
}

/** A block count as the number a blocks control applies (brief 19, 19 G.6 and
 * 19 G.7): a whole number, trimmed; anything else applies nothing. */
export function gpuBlockNumber(raw: string): number | null {
  const text = raw.trim()
  return /^\d+$/.test(text) ? Number(text) : null
}
