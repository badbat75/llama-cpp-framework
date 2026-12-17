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
): HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null {
  const control = document.getElementById(id)
  return control instanceof HTMLInputElement ||
    control instanceof HTMLSelectElement ||
    control instanceof HTMLTextAreaElement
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
): (HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement)[] {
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
): (HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement)[] {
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
): HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement | null {
  return fieldControls(key)[0] ?? null
}

/** Puts the focus on a control. The field wrapper holding the control and its
 * error scrolls to the nearest edge first, and for a control inside a source
 * picker's box the box scrolls to the top of the view (brief 50, 50.7 and its
 * review D1, WCAG 2.4.11). Any control a field holds is then focused without
 * scrolling, and the page scrolls so the field, its error line and all,
 * clears the sticky Save bar by --space-3 (CM7g): a refusal keeps its notice,
 * its control and its error in view together, and the focus ring is not cut
 * at the sticky Save bar's edge. A control with no field ancestor, or a page
 * with no Save bar, takes the plain focus. */
export function focusControl(control: HTMLElement | null) {
  if (control === null) return
  const field = control.closest('.field')
  const bar = document.querySelector('.save-bar')
  if (field === null || bar === null) {
    control.focus()
    return
  }
  const box = control.closest('div.source-picker')
  if (box !== null) box.scrollIntoView?.({ block: 'start' })
  field.scrollIntoView?.({ block: 'nearest' })
  control.focus({ preventScroll: true })
  // A refused save's alert grows the sticky Save bar AFTER the scrolls above
  // ran, so their scroll padding still holds the old height and the field's
  // error line stays under the bar: scroll the page by what the field still
  // hides, up to --space-3 above the bar (brief 50 review D1, WCAG 2.4.11).
  const measure = () => {
    const barTop = bar.getBoundingClientRect().top
    const space3 = parseFloat(
      getComputedStyle(document.documentElement).getPropertyValue('--space-3'),
    )
    const room = barTop - (Number.isNaN(space3) ? 0 : space3)
    const bottom = field.getBoundingClientRect().bottom
    if (bottom > room) {
      const by = Math.min(bottom - room, control.getBoundingClientRect().top)
      if (by > 0) window.scrollBy({ top: by })
    }
  }
  measure()
  // Content that lands late can grow the field after the focus: watch it and
  // measure again while the control holds the focus, for at most a second.
  if (typeof window.ResizeObserver !== 'function') return
  let stopped = false
  const observer = new window.ResizeObserver(() => {
    if (stopped) return
    measure()
  })
  const stop = () => {
    stopped = true
    observer.disconnect()
    control.removeEventListener('focusout', stop)
    clearTimeout(timer)
  }
  const timer = setTimeout(stop, 1000)
  control.addEventListener('focusout', stop)
  observer.observe(field)
}

/** Puts the focus on the marked field's first enabled control: a disabled one
 * takes no focus, so with none the focus stays where it is. */
export function focusField(key: string) {
  for (const control of fieldControls(key)) {
    if (!control.disabled) {
      focusControl(control)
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
      focusControl(control)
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
      focusControl(control)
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
