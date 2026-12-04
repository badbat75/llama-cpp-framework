// The rebase of a form page after a save met a change elsewhere (brief 41,
// fe/briefs/41-rebase-after-conflict.md): the page reads the document again and
// puts its own edits back on top. Both form pages (the model profile page and
// the instance profile entry) share these three steps.

/** The edits a save sends: a key's value, or null for the key's removal. */
export type Edits = Record<string, string | null>

/** The keys of the GPUs fieldset: one field over both (brief 41, R3). */
export const GPU_KEYS = ['device', 'tensor-split']

/** The keys the model pickers own (Assets card): their state is the picker's, so
 * they never enter the form's draft (brief 41, D1). */
export const PICKER_KEYS = [
  'model',
  'hf-repo',
  'hf-file',
  'mmproj',
  'model-draft',
  'hf-repo-draft',
]

/** The document's values with the edits on top: a null edit removes the key.
 * Picker keys are skipped: the picker keeps its own edit. */
export function applyEdits(
  values: Record<string, string>,
  edits: Edits,
): Record<string, string> {
  const out: Record<string, string> = { ...values }
  for (const [key, value] of Object.entries(edits)) {
    if (PICKER_KEYS.includes(key)) continue
    if (value === null) delete out[key]
    else out[key] = value
  }
  return out
}

/** The keys an edit clashes on: changed elsewhere to a value other than the
 * page read and other than the edit, mapped to the fresh value (null: gone). */
export function clashesOf(
  base: Record<string, string>,
  fresh: Record<string, string>,
  edits: Edits,
): Record<string, string | null> {
  const clash: Record<string, string | null> = {}
  for (const [key, sent] of Object.entries(edits)) {
    const now = fresh[key] ?? null
    if (now !== sent && now !== (base[key] ?? null)) clash[key] = now
  }
  return clash
}

/** The labels of the clashing fields in page order, joined for the bar's alert. */
export function clashLabels(
  rows: readonly { key: string; label?: string }[],
  clash: Record<string, unknown>,
): string {
  const labels = rows.flatMap((row) =>
    row.key in clash && row.label !== undefined ? [row.label] : [],
  )
  return [...new Set(labels)].join(', ')
}

/** Whether an edit still differs from the fresh values (not yet clean). */
export function stillEdited(
  fresh: Record<string, string>,
  edits: Edits,
): boolean {
  return Object.entries(edits).some(
    ([key, sent]) => (fresh[key] ?? null) !== sent,
  )
}
