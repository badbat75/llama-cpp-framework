// The cards of one model of one instance profile: the entry page of brief 26
// (fe/briefs/26-instance-profiles.md, 26.9 and 26.10), at
// `#/profiles/instance/<p>/models/<m>`. The cards, their renderer and the field
// mechanics are `ModelProfileCards.tsx`'s; this file narrows the table to the
// keys of `PLACEMENT_KEYS` in `crates/core/src/checks.rs`, which are the keys of
// the entry (keep the two lists in step), and gives the entry page the lists of
// rows its save reads. The keys that stayed with the model profile have no row
// here, and the three cards left with no field are not drawn.
//
// Two keys of the model profile document reach the cards for their rules alone,
// the files the entry cannot name: `mmproj` gates the Vision card, `model-draft`
// the draft group of the Speculative decoding card. The page shows them and
// never sends them.
//
// No user-visible text is here: every text is a key of
// `fe/src/strings/en_US.json`, read by `t`.
import type { ReactNode } from 'react'
import {
  CARDS,
  ProfileCard,
  cardHeadingId,
  numberStates as numberStatesOf,
  rowsOf,
  type CardFields,
  type CardsProps,
  type CheckboxRow,
  type DeviceRow,
  type FieldRow,
  type NumberRow,
  type SelectRow,
  type TextRow,
} from './ModelProfileCards.tsx'
import { cardIdOfKey } from './formFocus.ts'
import { t } from './strings.ts'

export {
  boxedError,
  boxedSend,
  checkboxDirty,
  checkboxError,
  checkboxSend,
  checkboxState,
  deviceSend,
  deviceState,
  fieldId,
  fieldPlace,
  numberError,
  numberSend,
  ruleLocked,
  selectSend,
  selectState,
  textError,
  textSend,
  unlockControl,
} from './ModelProfileCards.tsx'

/** The keys of the entry (brief 26): the mirror of `PLACEMENT_KEYS` in
 * `crates/core/src/checks.rs`, which says why each key moves and lists the keys
 * that stayed. */
const ENTRY_KEYS = [
  'device',
  'split-mode',
  'tensor-split',
  'override-tensor',
  'n-gpu-layers',
  'n-cpu-moe',
  'n-cpu-ffn',
  'moe-cache-mib',
  'moe-cache-cpu-share',
  'op-offload',
  'repack',
  'no-host',
  'lazy-mode',
  'load-mode',
  'fit',
  'fit-ctx',
  'fit-target',
  'device-draft',
  'n-gpu-layers-draft',
  'mmproj-device',
  'mmproj-offload',
  'ctx-size',
  'parallel',
  'kv-unified',
  'kv-unified-per-slot',
  'batch-size',
  'ubatch-size',
  'cache-type-k',
  'cache-type-v',
  'flash-attn',
  'cache-ram',
  'ctx-checkpoints',
  'checkpoint-min-step',
  'spec-draft-n-ubatch',
  'spec-draft-type-k',
  'spec-draft-type-v',
  'load-on-startup',
]

/** The notes this page keeps: a note reads no key, so the rule above cannot
 * keep it. Each speaks for fields that are here: the two that read the model
 * file with the MoE keys, and the one of the draft cache types. */
const ENTRY_NOTES = ['moe-reading-note', 'moe-dense-note', 'draft-cache-note']

type Row = CardFields['rows'][number]

/** The row this page draws (26.10's one rule): a field whose key is in
 * `ENTRY_KEYS`, a note whose key is in `ENTRY_NOTES`, the model file's facts
 * line of the GPU distribution card. A group is kept while a field of its key is
 * left in it. */
function onEntry(row: Row): boolean {
  if (row.kind === 'group')
    return row.rows.some((one) => onEntry(one) && one.kind !== 'note')
  if (row.kind === 'note') return ENTRY_NOTES.includes(row.key)
  if (row.kind === 'facts' || row.kind === 'gpu-summary') return true
  return ENTRY_KEYS.includes(row.key)
}

/** The rows of one card as this page draws them: the rows of `onEntry`, a group
 * with its own rows filtered the same way. */
function entryRows(rows: Row[]): Row[] {
  return rows
    .map((row) =>
      row.kind === 'group' ? { ...row, rows: row.rows.filter(onEntry) } : row,
    )
    .filter(onEntry)
}

/** The rows the Common card takes out of the cards that held them (86.21), in
 * the order it draws them. `device` is the GPUs fieldset: its row composes the
 * `tensor-split` weights too. */
const COMMON_KEYS = [
  'ctx-size',
  'parallel',
  'batch-size',
  'ubatch-size',
  'cache-type-k',
  'cache-type-v',
  'n-gpu-layers',
  'device',
]

/** The cards of the entry page (26.10): `CARDS` filtered by `ENTRY_KEYS`, in
 * the model page's order, with a card left with no field dropped. The three
 * cards the entry leaves no field on (Embeddings, Chat / reasoning and Sampling
 * overrides) are not drawn; every card keeps its own intro and About. The
 * Common card comes first (86.21, 86.23): its rows leave the cards below. */
function entryCards(): CardFields[] {
  const cards = CARDS.map((card) => ({
    ...card,
    rows: entryRows(card.rows).filter((row) => !COMMON_KEYS.includes(row.key)),
  })).filter((card) =>
    card.rows.some((row) => onEntry(row) && row.kind !== 'note'),
  )
  const every = CARDS.flatMap((card) => entryRows(card.rows))
  const common: CardFields = {
    id: 'common',
    title: t('instance-profile-entry-common-card'),
    introLines: t('instance-profile-entry-common-intro').split('\n'),
    rows: COMMON_KEYS.flatMap((key) => every.filter((row) => row.key === key)),
  }
  return [common, ...cards]
}

/** The ids of the cards the page draws, in page order (23 K.5). */
export function cardIds(): string[] {
  return entryCards().map((card) => card.id)
}

/** The card holding the field of `key`, for the focus moves of 23 K.6. */
export function cardOf(key: string): string | undefined {
  return cardIdOfKey(entryCards(), key)
}

/** The jump list of 196, in card order: each card's heading id and the title
 * its jump button is named by. */
export function cardJumps(): { id: string; title: string }[] {
  return entryCards().map((card) => ({
    id: cardHeadingId(card.id),
    title: card.title,
  }))
}

/** The rows of the cards this page draws: a key that stayed with the model
 * profile has no field and no row here. */
export function entryFieldRows(): FieldRow[] {
  return rowsOf(entryCards())
}

/** The select rows the form edits, in the page's order. */
export function pageEditableRows(): SelectRow[] {
  return entryFieldRows().filter(
    (one): one is SelectRow =>
      one.kind === 'select' && one.editable === true && one.box !== true,
  )
}

/** The checkbox rows the form edits, in the page's order. */
export function pageCheckboxRows(): CheckboxRow[] {
  return entryFieldRows().filter(
    (one): one is CheckboxRow =>
      one.kind === 'checkbox' && one.editable === true,
  )
}

/** The device rows the form edits, in the page's order. */
export function pageDeviceRows(): DeviceRow[] {
  return entryFieldRows().filter(
    (one): one is DeviceRow => one.kind === 'device' && one.editable === true,
  )
}

/** The number rows the form edits, in the order their fields sit in. */
export function pageNumberRows(): NumberRow[] {
  return entryFieldRows().filter(
    (one): one is NumberRow => one.kind === 'number' && one.editable === true,
  )
}

/** The number rows and the select and text rows with a Default box (brief
 * 108b), the rows the form keeps in `boxed`, in the page's order. */
export function pageBoxedRows(): (NumberRow | SelectRow | TextRow)[] {
  return entryFieldRows().filter(
    (one): one is NumberRow | SelectRow | TextRow =>
      (one.kind === 'number' && one.editable === true) ||
      ((one.kind === 'select' || one.kind === 'text') &&
        one.editable === true &&
        one.box === true),
  )
}

/** The text rows the form edits, in the page's order. */
export function pageTextRows(): TextRow[] {
  return entryFieldRows().filter(
    (one): one is TextRow =>
      one.kind === 'text' && one.editable === true && one.box !== true,
  )
}

/** The rows the save checks, in the order the fields sit on screen. */
export function checkRows(): (NumberRow | TextRow | CheckboxRow)[] {
  return entryFieldRows().filter(
    (one): one is NumberRow | TextRow | CheckboxRow =>
      (one.kind === 'number' ||
        one.kind === 'text' ||
        one.kind === 'checkbox') &&
      one.editable === true,
  )
}

/** The box state of every number field the entry edits, as `values` leaves it. */
export function numberStates(values: Record<string, string>) {
  return numberStatesOf(values, pageBoxedRows())
}

/** What the entry page gives the card list: the model page's props, and the
 * server profile whose `Devices` limit the GPU list and every device select. */
type EntryCardsProps = CardsProps & {
  devicesOf: string
  /** 87.22: the GPU card's intro link opens the Common card and focuses its
   * first GPU checkbox. */
  gpuCommon: () => void
}

/** The GPU card's intro (87.22): the sentence with its {0} a text-link button
 * that names the Common card. */
function gpuIntro(onCommon: () => void): ReactNode {
  const [before, after] = t('instance-profile-entry-gpu-intro').split('{0}')
  return (
    <>
      {before}
      <button type="button" className="text-link" onClick={onCommon}>
        {t('instance-profile-entry-gpu-intro-link')}
      </button>
      {after}
    </>
  )
}

/** The cards, in the order of the table, each with the fields of its rows. The
 * GPUs fieldset in Common is hinted with the server profile its devices come
 * from (86.22b); the GPU distribution card's intro speaks for the entry alone. */
export default function EntryCards({
  devicesOf,
  gpuCommon,
  gpu,
  ...page
}: EntryCardsProps) {
  const entryGpu =
    gpu === undefined
      ? undefined
      : {
          ...gpu,
          devicesHint:
            devicesOf === ''
              ? undefined
              : t('instance-profile-entry-devices-of', devicesOf),
        }
  return (
    <>
      {entryCards().map((card) => (
        <ProfileCard
          key={card.title}
          card={
            card.id === 'gpu'
              ? { ...card, introNode: gpuIntro(gpuCommon) }
              : card
          }
          page={{ ...page, gpu: entryGpu }}
        />
      ))}
    </>
  )
}
