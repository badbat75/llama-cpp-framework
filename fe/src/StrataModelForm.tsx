// The Strata form of a model profile (fe/briefs/98c-strata-model-profile.md,
// sections 2 and 3, and brief 121): the Strata part's two folding cards, Model
// files and Speculation, with the rows of the Strata form in the brief's order,
// each a field with an About toggle. The sampling and reasoning rows are the
// profile's own (Every engine). The state lives in `useStrataForm`, which the
// model profile page owns beside the llama.cpp form's, so one Save bar writes
// both; `StrataModelForm` draws the cards. A save sends only the rows it
// changed, null for a row put back to its default (98c.2); nothing is written
// before Save.
import { useEffect, useId, useRef, useState } from 'react'
import { boxText, boxedFrom, type Boxed } from './boxed.ts'
import { flushSync } from 'react-dom'
import Card from './Card.tsx'
import { useCardMemory } from './CardControls.tsx'
import { focusControl } from './formFocus.ts'
import {
  DefaultBoxField,
  DefaultBoxSelect,
  GroupField,
  UnsetNote,
  useFieldsOff,
  type ElsewhereProp,
} from './Field.tsx'
import { clashesOf, type Edits } from './rebase.ts'
import { described } from './StrataServerForm.tsx'
import {
  shapeFewer,
  shapeNamed,
  shapeTakes,
  useMarkedOpen,
} from './strataShape.ts'
import {
  DECIMAL_TEXT,
  cardHeadingId,
  decimalText,
} from './ModelProfileCards.tsx'
import { Icon } from './Icon.tsx'
import { useFieldErrors, type RefusalTable } from './refusal.ts'
import { t } from './strings.ts'

/** The text rows: a path, a name or a text, '' is the row's default (absent). */
const TEXT_KEYS = [
  'arch',
  'pack',
  'native',
  'ple-gguf',
  'native-dense-gguf',
  'mtp',
  'expert-profile',
  'expert-profile-save',
  'tokenizer',
  'mmproj',
] as const

/** The rows with a default box beside their text (98c.6); Shape (108c) is a
 * select behind its box, its text one of `SHAPES`. */
const NUMBER_KEYS = ['shape', 'spec', 'spec-min-p'] as const

/** The Shapes the select lists, and the one an untick from no key shows. */
const SHAPES = ['q4_lite', 'hy4', 'inkling2', 'nemochonk']

type TextKey = (typeof TEXT_KEYS)[number]
type NumberKey = (typeof NUMBER_KEYS)[number]
type Key = TextKey | NumberKey

/** The rows of the form, by the key the file names them with. */
type Draft = Record<TextKey, string> & Record<NumberKey, Boxed>

const KEYS: Key[] = [...TEXT_KEYS, ...NUMBER_KEYS]

/** The rows and their labels in page order, for the bar's clash sentence. */
export function strataRows(): { key: Key; label: string }[] {
  return [
    { key: 'shape', label: t('strata-model-shape') },
    { key: 'arch', label: t('strata-model-arch') },
    { key: 'pack', label: t('strata-model-pack') },
    { key: 'native', label: t('strata-model-native') },
    { key: 'ple-gguf', label: t('strata-model-ple') },
    { key: 'native-dense-gguf', label: t('strata-model-dense') },
    { key: 'mtp', label: t('strata-model-mtp') },
    { key: 'expert-profile', label: t('strata-model-expert') },
    { key: 'expert-profile-save', label: t('strata-model-expert-save') },
    { key: 'tokenizer', label: t('strata-model-tokenizer') },
    { key: 'mmproj', label: t('strata-model-mmproj') },
    { key: 'spec', label: t('strata-model-spec') },
    { key: 'spec-min-p', label: t('strata-model-spec-min-p') },
  ]
}

/** The rows a shape may refuse, in page order (SH2c.8). */
const SHAPE_ORDER: Key[] = [
  'pack',
  'native',
  'ple-gguf',
  'native-dense-gguf',
  'mtp',
  'expert-profile',
  'expert-profile-save',
  'spec',
  'spec-min-p',
]

/** The whole-number row and its range (98c.6): the refusal names its minimum. */
const WHOLE: Partial<Record<NumberKey, { min: number; max?: number }>> = {
  spec: { min: 1 },
}

/** The share rows: a decimal from 0 to 1, with a decimal comma read as a point
 * (the page's float rule, ModelProfileCards.tsx). */
const SHARE: NumberKey[] = ['spec-min-p']

function textOf(v: Record<string, string>, key: string): string | undefined {
  return typeof v[key] === 'string' ? v[key] : undefined
}

/** The form's rows from the file's values (98c.2): an absent key is the
 * control's default state. */
function fromValues(v: Record<string, string>): Draft {
  const text = {} as Record<TextKey, string>
  for (const key of TEXT_KEYS) text[key] = textOf(v, key) ?? ''
  const number = {} as Record<NumberKey, Boxed>
  for (const key of NUMBER_KEYS) number[key] = boxedFrom(textOf(v, key))
  return { ...text, ...number }
}

/** What each row sends: null for a row at its default, else its text (98c.5
 * sends a path trimmed of spaces and tabs). */
function sendOf(d: Draft): Record<Key, string | null> {
  const out = {} as Record<Key, string | null>
  for (const key of TEXT_KEYS)
    out[key] = d[key].trim() === '' ? null : d[key].trim()
  for (const key of NUMBER_KEYS) {
    const b = d[key]
    out[key] = b.ticked ? null : numberText(key, b.text) || null
  }
  return out
}

/** The text of a number row as the check reads it and the save sends it. */
function numberText(key: NumberKey, text: string): string {
  return SHARE.includes(key) ? decimalText(text) : text.trim()
}

/** The error of an unticked number row's text (98c.6), `undefined` when it is a
 * number of the row's kind: a share, or a whole number. The ranges are the
 * manager's (98c.4), so a number out of range is sent and refused there. */
function numberError(key: NumberKey, text: string): string | undefined {
  const s = numberText(key, text)
  if (SHARE.includes(key))
    return DECIMAL_TEXT.test(s) ? undefined : t('field-error-share')
  const bounds = WHOLE[key]
  if (bounds === undefined || /^[+-]?\d+$/.test(s)) return undefined
  const { min, max } = bounds
  return max === undefined
    ? t('field-error-number-min', String(min))
    : t('field-error-number', String(min), String(max))
}

/** The client's checks (98c.6): an unticked number row whose text is no number
 * of its kind. */
function checks(d: Draft): [Key, string][] {
  const out: [Key, string][] = []
  for (const key of NUMBER_KEYS) {
    const b = d[key]
    if (b.ticked) continue
    const error = numberError(key, b.text)
    if (error !== undefined) out.push([key, error])
  }
  return out
}

/** The refusals this form knows (98c.4): the text of each key, and the row the
 * key's first argument names. */
export const STRATA_REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'strata-model-key-missing':
        return t('api-strata-model-key-missing', ...args)
      case 'strata-shape-engine':
        return t('api-strata-shape-engine', ...args)
      case 'strata-spec-needs-prefill-in':
        return t('api-strata-spec-needs-prefill-in', ...args)
      case 'strata-shape-key':
        return t('api-strata-shape-key', ...args)
      case 'strata-kv-value':
        return t('api-strata-kv-value', ...args)
      case 'strata-write-path':
        return t('api-strata-write-path', ...args)
      case 'strata-sampling-out-of-range':
        return t('api-strata-sampling-out-of-range', ...args)
      case 'not-one-of':
        return t('api-not-one-of', ...args)
      case 'not-whole-number-in-range':
        return t('api-not-whole-number-in-range', ...args)
      case 'not-a-number':
        return t('api-not-a-number', ...args)
      case 'share-out-of-range':
        return t('api-share-out-of-range', ...args)
      case 'model-profile-unknown-key':
        return t('api-model-profile-unknown-key', ...args)
      default:
        return undefined
    }
  },
  field: (key, args) => {
    switch (key) {
      case 'strata-model-key-missing':
      case 'strata-shape-engine':
      case 'strata-write-path':
      case 'strata-sampling-out-of-range':
      case 'not-one-of':
      case 'not-whole-number-in-range':
      case 'not-a-number':
      case 'share-out-of-range':
      case 'model-profile-unknown-key':
      case 'strata-shape-key':
        return args[0]
      case 'strata-kv-value':
        return 'shape'
      case 'strata-spec-needs-prefill-in':
        return 'spec'
      default:
        return undefined
    }
  },
}

/** A text row: a group with its input, marked as the shared text field marks
 * its input (no autocomplete, no spelling aids: 98c.5). */
export function TextRow({
  id,
  label,
  hint,
  error,
  changed,
  value,
  placeholder,
  notice,
  elsewhere,
  onChange,
}: {
  id: string
  label: string
  hint: string
  error: string | undefined
  changed: boolean
  value: string
  placeholder: string
  /** A line under the input, named by it (the shape's refusal, brief 109s). */
  notice?: { id: string; text: string }
  elsewhere?: ElsewhereProp
  onChange: (value: string) => void
}) {
  const disabled = useFieldsOff(undefined)
  return (
    <GroupField
      id={id}
      label={label}
      hint={hint}
      error={error}
      changed={changed}
      elsewhere={elsewhere}
      after={
        notice === undefined ? undefined : (
          <UnsetNote id={notice.id} text={notice.text} />
        )
      }
    >
      <input
        id={`${id}-control`}
        type="text"
        className="mono"
        spellCheck={false}
        autoCapitalize="off"
        autoCorrect="off"
        autoComplete="off"
        aria-labelledby={`${id}-label`}
        aria-invalid={error === undefined ? undefined : 'true'}
        aria-describedby={[
          described(id, error, changed),
          elsewhere?.id,
          notice?.id,
        ]
          .filter((one) => one !== undefined && one !== '')
          .join(' ')}
        placeholder={placeholder}
        value={value}
        disabled={disabled}
        onChange={(e) => onChange(e.target.value)}
      />
    </GroupField>
  )
}

/** The state of the Strata form (98c.2): the page owns it beside the llama.cpp
 * form's, so one Save bar writes both. `values` is the form's keys as the read
 * gave them; `onEdit` tells the page an edit was made (its status line and
 * restart offer answer it). */
export function useStrataForm(
  values: Record<string, string>,
  onEdit: () => void,
) {
  const fid = useId()
  const [loaded, setLoaded] = useState(values)
  const [draft, setDraft] = useState(() => fromValues(values))
  const { errors, set: setErrors, clear: clearError } = useFieldErrors<Key>()
  // The folding cards (98c.8): Model files open on a first arrival, the other
  // closed.
  const cardMemory = useCardMemory(
    'model-profile-strata',
    ['strata-model-files', 'strata-model-speculation'],
    ['strata-model-speculation'],
  )

  // The rows the shape does not take stay drawn while they held a value when the
  // shape last changed or the file was read, so clearing one keeps its row for
  // the next render (SH2c.1, SH2c.4).
  const shape = shapeNamed(draft.shape.ticked ? '' : draft.shape.text)
  const [basis, setBasis] = useState({ shape, draft })
  if (basis.shape !== shape) setBasis({ shape, draft })
  const held = (d: Draft, key: Key) => {
    const value = d[key]
    return typeof value === 'string'
      ? value.trim() !== ''
      : !value.ticked && value.text.trim() !== ''
  }
  /** Whether a row is drawn: the shape takes it, or it held a value. */
  const shown = (key: Key) => shapeTakes(shape, key) || held(basis.draft, key)
  /** The rows the shape refuses that hold a value now, in page order. */
  const marked = SHAPE_ORDER.filter(
    (key) => !shapeTakes(shape, key) && held(draft, key),
  )
  /** The card a row sits on. */
  const cardOf = (key: Key) =>
    key === 'spec' || key === 'spec-min-p'
      ? 'strata-model-speculation'
      : 'strata-model-files'
  // A card holding a marked row is open (SH2c.4a).
  const cards = useMarkedOpen(cardMemory, [...new Set(marked.map(cardOf))])
  // The error replaces the notice while the row is invalid (SH2c.14).
  const noticeOf = (key: Key) =>
    marked.includes(key) && errors[key] === undefined
      ? {
          id: `${fid}-${key}-shape`,
          // A row with a Default box is cleared by ticking it.
          text:
            typeof draft[key] === 'string'
              ? t('strata-shape-not-taken', shape)
              : t('strata-shape-not-taken-default', shape),
        }
      : undefined

  const sent = sendOf(draft)
  const was = sendOf(fromValues(loaded))
  const changedKeys = KEYS.filter((key) => sent[key] !== was[key])
  const speculationDrawn = shown('spec') || shown('spec-min-p')
  /** The rows a save sends: each changed key, null for a row put back. */
  const changes: Record<string, string | null> = Object.fromEntries(
    changedKeys.map((key) => [key, sent[key]]),
  )

  // The changes and their base as the last render had them, for a read again
  // that lands after them (brief 41): an edit made while the read runs counts.
  const latest = useRef({ changes, loaded })
  useEffect(() => {
    latest.current = { changes, loaded }
  })

  // The keys changed elsewhere (brief 41): the fresh value of each, null when
  // it is gone.
  const [clashes, setClashes] = useState<Record<string, string | null>>({})

  /** The fresh keys become the base, the edits stay on top; answers the keys
   * that clashed with them. */
  function layOver(
    fresh: Record<string, string>,
    base: Record<string, string>,
    edits: Edits,
  ) {
    const next = { ...fresh }
    for (const [key, value] of Object.entries(edits))
      if (value === null) delete next[key]
      else next[key] = value
    setLoaded(fresh)
    reset(next)
    return clashesOf(base, fresh, edits)
  }

  /** Focus on a row: its control, else its default box; its card opens first,
   * as a refusal may name a row in a folded card. */
  function focusField(key: Key) {
    cardMemory.open(cardOf(key))
    const control = document.getElementById(`${fid}-${key}-control`) as
      HTMLInputElement | HTMLSelectElement | null
    focusControl(
      control !== null && !control.disabled
        ? control
        : document.getElementById(`${fid}-${key}-box`),
    )
  }

  function edit<K extends Key>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }))
    clearError(key)
    onEdit()
  }

  /** A default box's tick and text (98c.6): the text stays while ticked. */
  const tick = (key: NumberKey) => (ticked: boolean) =>
    edit(key, { ...draft[key], ticked })
  const text = (key: NumberKey) => (value: string) =>
    edit(key, { ...draft[key], text: value })
  const tickShape = (ticked: boolean) =>
    edit('shape', {
      ticked,
      text: !ticked && draft.shape.text === '' ? SHAPES[0]! : draft.shape.text,
    })

  /** Both the draft and the rows the shape keeps drawn follow `next`. */
  function reset(next: Record<string, string>) {
    setDraft(fromValues(next))
    setBasis({ shape: shapeNamed(next.shape), draft: fromValues(next) })
  }

  return {
    fid,
    draft,
    errors,
    setErrors,
    cards,
    shape,
    shown,
    marked,
    noticeOf,
    isChanged: (key: Key) => changedKeys.includes(key),
    /** The changed rows of a card, the count its folded heading says. */
    changesOn: (card: string) =>
      changedKeys.filter((key) => cardOf(key) === card).length,
    speculationDrawn,
    /** The cards drawn, as the page's jump list names them. */
    jumps: () => [
      {
        id: cardHeadingId('strata-model-files'),
        title: t('strata-model-files'),
      },
      ...(speculationDrawn
        ? [
            {
              id: cardHeadingId('strata-model-speculation'),
              title: t('strata-model-speculation'),
            },
          ]
        : []),
    ],
    changes,
    dirty: changedKeys.length > 0,
    /** The keys the read gave, the base the changes are measured against. */
    loaded,
    edit,
    tick,
    text,
    tickShape,
    focusField,
    /** The client's checks (98c.6), else the first row the shape refuses
     * (SH2c.8): the rows to mark and, first, the one to focus. */
    failures(): [Key, string][] {
      const failed = checks(draft)
      const refused = marked[0]
      return failed.length === 0 && refused !== undefined
        ? [[refused, t('api-strata-shape-key', refused, shape)]]
        : failed
    },
    /** The row a refusal marks: the key it names, and the Shape row for a key
     * the shape refuses that this page draws no row for (SH2c.10). */
    refused(key: string | undefined, field: string | undefined) {
      const named = KEYS.find((one) => one === field)
      return key === 'strata-shape-key' &&
        (named === undefined || !shown(named))
        ? 'shape'
        : named
    },
    /** The form arrives with a read: its keys are the base. */
    adopt(next: Record<string, string>) {
      setLoaded(next)
      reset(next)
      setClashes({})
    },
    discard() {
      reset(loaded)
      setErrors({})
      setClashes({})
    },
    /** A save went through: the rows it sent are the loaded ones now, what the
     * user typed while it ran is kept (33b). */
    saved(sentDraft: typeof draft, wrote: Record<string, string | null>) {
      const next = { ...loaded }
      for (const [key, value] of Object.entries(wrote))
        if (value === null) delete next[key]
        else next[key] = value
      setLoaded(next)
      setClashes({})
      setDraft((d) => (d === sentDraft ? fromValues(next) : d))
      setBasis({ shape: shapeNamed(next.shape), draft: fromValues(next) })
    },
    /** The form read again after a save met a change (brief 41): the fresh keys
     * are the base, the edits made so far stay on top. Answers the keys that
     * clashed, which the rows show unless the read is `quiet`. */
    rebase(fresh: Record<string, string>, quiet: boolean) {
      const { changes: edits, loaded: base } = latest.current
      const clash = layOver(fresh, base, edits)
      setClashes(quiet ? {} : clash)
      return clash
    },
    /** A read again beside the form adopted a new revision: the fresh keys are
     * its base. */
    follow(fresh: Record<string, string>) {
      const clash = layOver(fresh, loaded, changes)
      setClashes((c) => ({ ...c, ...clash }))
      return clash
    },
    /** The line of a row whose key clashed while the edit of it stands. */
    elsewhere(key: Key): ElsewhereProp | undefined {
      if (!(key in clashes) || !changedKeys.includes(key)) return undefined
      return {
        id: `${fid}-${key}-elsewhere`,
        value: clashes[key] ?? null,
        onUse: () => {
          flushSync(() => {
            setDraft((d) => ({ ...d, [key]: fromValues(loaded)[key] }))
            setClashes((c) => {
              const next = { ...c }
              delete next[key]
              return next
            })
            clearError(key)
          })
          focusField(key)
        },
      }
    },
    own: shapeFewer(shape),
    /** What an instance cannot start without (98c.3), by the shape: the notice
     * stands while either of the two is unnamed, as the draft says. */
    incomplete: (shape === 'nemochonk'
      ? [draft.pack, draft.tokenizer]
      : shapeFewer(shape)
        ? [draft.native, draft.tokenizer]
        : [draft.pack, draft.native]
    ).some((one) => one.trim() === ''),
  }
}

export type StrataForm = ReturnType<typeof useStrataForm>

/** The Strata part's cards (98c.8): Model files, and Speculation while a row of
 * it is drawn. Where the page has a jump list, their headings are its
 * targets. */
export default function StrataModelForm({
  form,
  jumpTargets,
}: {
  form: StrataForm
  jumpTargets: boolean
}) {
  const {
    fid,
    draft: v,
    errors,
    cards,
    shape,
    shown,
    noticeOf,
    isChanged,
  } = form
  const { own, tick, text, tickShape, edit, elsewhere } = form
  const nemochonk = shape === 'nemochonk'
  const headingId = (card: string) =>
    jumpTargets ? cardHeadingId(card) : undefined
  const frozen = useFieldsOff(undefined)
  return (
    <>
      {form.incomplete && (
        <p className="notice">
          <Icon name="triangle-alert" />
          {nemochonk
            ? t('strata-model-incomplete-nemochonk')
            : own
              ? t('strata-model-incomplete-own')
              : t('strata-model-incomplete')}
        </p>
      )}
      <Card
        title={t('strata-model-files')}
        open={cards.isOpen('strata-model-files')}
        onToggle={() => cards.toggle('strata-model-files')}
        bodyId={`${fid}-files`}
        headingId={headingId('strata-model-files')}
        changes={form.changesOn('strata-model-files')}
      >
        <DefaultBoxSelect
          id={`${fid}-shape`}
          elsewhere={elsewhere('shape')}
          label={t('strata-model-shape')}
          hint={t('strata-model-shape-hint')}
          error={errors.shape}
          changed={isChanged('shape')}
          box={t('field-default')}
          ticked={v.shape.ticked}
          value={v.shape.text}
          options={[
            // Display only while ticked: the general engine, never sent.
            ...(v.shape.ticked
              ? [{ value: '', text: t('strata-model-shape-general') }]
              : []),
            ...SHAPES.map((value) => ({ value, text: value })),
          ]}
          known=""
          notice={
            shapeFewer(shape)
              ? {
                  id: `${fid}-shape-fewer`,
                  text: t('strata-shape-fewer', shape),
                }
              : undefined
          }
          disabled={frozen}
          onTick={tickShape}
          onChange={text('shape')}
        />
        <TextRow
          id={`${fid}-arch`}
          elsewhere={elsewhere('arch')}
          label={t('strata-model-arch')}
          hint={
            nemochonk
              ? t('strata-model-arch-hint-nemochonk')
              : t('strata-model-arch-hint')
          }
          error={errors.arch}
          changed={isChanged('arch')}
          value={v.arch}
          placeholder={nemochonk ? shape : t('strata-model-arch-placeholder')}
          onChange={(value) => edit('arch', value)}
        />
        {shown('pack') && (
          <TextRow
            id={`${fid}-pack`}
            elsewhere={elsewhere('pack')}
            label={t('strata-model-pack')}
            hint={
              nemochonk
                ? t('strata-model-pack-hint-nemochonk')
                : own
                  ? t('strata-model-pack-hint-shape', shape)
                  : t('strata-model-pack-hint')
            }
            error={errors.pack}
            changed={isChanged('pack')}
            value={v.pack}
            placeholder={t('strata-model-pack-placeholder')}
            notice={noticeOf('pack')}
            onChange={(value) => edit('pack', value)}
          />
        )}
        {shown('native') && (
          <TextRow
            id={`${fid}-native`}
            elsewhere={elsewhere('native')}
            label={t('strata-model-native')}
            hint={
              shapeTakes(shape, 'native')
                ? t('strata-model-native-hint')
                : t('strata-model-native-hint-shape', shape)
            }
            error={errors.native}
            changed={isChanged('native')}
            value={v.native}
            placeholder={t('strata-model-native-placeholder')}
            notice={noticeOf('native')}
            onChange={(value) => edit('native', value)}
          />
        )}
        {shown('ple-gguf') && (
          <TextRow
            id={`${fid}-ple-gguf`}
            elsewhere={elsewhere('ple-gguf')}
            label={t('strata-model-ple')}
            hint={t('strata-model-ple-hint')}
            error={errors['ple-gguf']}
            changed={isChanged('ple-gguf')}
            value={v['ple-gguf']}
            placeholder={t('strata-model-ple-placeholder')}
            notice={noticeOf('ple-gguf')}
            onChange={(value) => edit('ple-gguf', value)}
          />
        )}
        {shown('native-dense-gguf') && (
          <TextRow
            id={`${fid}-native-dense-gguf`}
            elsewhere={elsewhere('native-dense-gguf')}
            label={t('strata-model-dense')}
            hint={t('strata-model-dense-hint')}
            error={errors['native-dense-gguf']}
            changed={isChanged('native-dense-gguf')}
            value={v['native-dense-gguf']}
            placeholder={t('strata-model-dense-placeholder')}
            notice={noticeOf('native-dense-gguf')}
            onChange={(value) => edit('native-dense-gguf', value)}
          />
        )}
        {shown('mtp') && (
          <TextRow
            id={`${fid}-mtp`}
            elsewhere={elsewhere('mtp')}
            label={t('strata-model-mtp')}
            hint={t('strata-model-mtp-hint')}
            error={errors.mtp}
            changed={isChanged('mtp')}
            value={v.mtp}
            placeholder={t('strata-model-mtp-placeholder')}
            notice={noticeOf('mtp')}
            onChange={(value) => edit('mtp', value)}
          />
        )}
        {shown('expert-profile') && (
          <TextRow
            id={`${fid}-expert-profile`}
            elsewhere={elsewhere('expert-profile')}
            label={t('strata-model-expert')}
            hint={t('strata-model-expert-hint')}
            error={errors['expert-profile']}
            changed={isChanged('expert-profile')}
            value={v['expert-profile']}
            placeholder={t('strata-model-expert-placeholder')}
            notice={noticeOf('expert-profile')}
            onChange={(value) => edit('expert-profile', value)}
          />
        )}
        {shown('expert-profile-save') && (
          <TextRow
            id={`${fid}-expert-profile-save`}
            elsewhere={elsewhere('expert-profile-save')}
            label={t('strata-model-expert-save')}
            hint={t('strata-model-expert-save-hint')}
            error={errors['expert-profile-save']}
            changed={isChanged('expert-profile-save')}
            value={v['expert-profile-save']}
            placeholder={t('strata-model-expert-save-placeholder')}
            notice={noticeOf('expert-profile-save')}
            onChange={(value) => edit('expert-profile-save', value)}
          />
        )}
        <TextRow
          id={`${fid}-tokenizer`}
          elsewhere={elsewhere('tokenizer')}
          label={t('strata-model-tokenizer')}
          hint={
            nemochonk
              ? t('strata-model-tokenizer-hint-nemochonk')
              : own
                ? t('strata-model-tokenizer-hint-own', shape)
                : t('strata-model-tokenizer-hint')
          }
          error={errors.tokenizer}
          changed={isChanged('tokenizer')}
          value={v.tokenizer}
          placeholder={own ? '' : t('strata-model-tokenizer-placeholder')}
          onChange={(value) => edit('tokenizer', value)}
        />
        <TextRow
          id={`${fid}-mmproj`}
          elsewhere={elsewhere('mmproj')}
          label={t('strata-model-mmproj')}
          hint={
            nemochonk
              ? t('strata-model-mmproj-hint-nemochonk')
              : t('strata-model-mmproj-hint')
          }
          error={errors.mmproj}
          changed={isChanged('mmproj')}
          value={v.mmproj}
          placeholder={t('strata-model-mmproj-placeholder')}
          onChange={(value) => edit('mmproj', value)}
        />
      </Card>
      {form.speculationDrawn && (
        <Card
          title={t('strata-model-speculation')}
          open={cards.isOpen('strata-model-speculation')}
          onToggle={() => cards.toggle('strata-model-speculation')}
          bodyId={`${fid}-speculation`}
          headingId={headingId('strata-model-speculation')}
          changes={form.changesOn('strata-model-speculation')}
        >
          {shown('spec') && (
            <DefaultBoxField
              id={`${fid}-spec`}
              elsewhere={elsewhere('spec')}
              label={t('strata-model-spec')}
              hint={t('strata-model-spec-hint')}
              error={errors.spec}
              changed={isChanged('spec')}
              box={t('option-default')}
              ticked={v.spec.ticked}
              text={boxText(v.spec)}
              numeric
              words={t('field-default-words-engine')}
              after={
                noticeOf('spec') === undefined ? undefined : (
                  <UnsetNote
                    id={noticeOf('spec')!.id}
                    text={noticeOf('spec')!.text}
                  />
                )
              }
              sectionNoteId={noticeOf('spec')?.id}
              onTick={tick('spec')}
              onText={text('spec')}
            />
          )}
          {shown('spec-min-p') && (
            <DefaultBoxField
              id={`${fid}-spec-min-p`}
              elsewhere={elsewhere('spec-min-p')}
              label={t('strata-model-spec-min-p')}
              hint={t('strata-model-spec-min-p-hint')}
              error={errors['spec-min-p']}
              changed={isChanged('spec-min-p')}
              box={t('option-default')}
              ticked={v['spec-min-p'].ticked}
              text={boxText(v['spec-min-p'])}
              numeric
              words={t('field-default-words-engine')}
              after={
                noticeOf('spec-min-p') === undefined ? undefined : (
                  <UnsetNote
                    id={noticeOf('spec-min-p')!.id}
                    text={noticeOf('spec-min-p')!.text}
                  />
                )
              }
              sectionNoteId={noticeOf('spec-min-p')?.id}
              onTick={tick('spec-min-p')}
              onText={text('spec-min-p')}
            />
          )}
        </Card>
      )}
    </>
  )
}
