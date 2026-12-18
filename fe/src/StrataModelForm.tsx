// The Strata model profile's form (fe/briefs/98c-strata-model-profile.md,
// sections 2 and 3): three folding cards, Model files, Speculation and Sampling
// and reasoning, with the rows of a Strata model document in the brief's order,
// each a field with an About toggle. The model profile page draws it for a
// document whose engine is strata (ModelProfilePage.tsx, Content); a llama.cpp
// model profile keeps its own cards. Save sends only the rows it changed, null
// for a row put back to its default (98c.2); nothing is written before Save.
import { useId, useRef, useState } from 'react'
import { flushSync } from 'react-dom'
import { boxText, boxedFrom, type Boxed } from './boxed.ts'
import Card from './Card.tsx'
import { useCardMemory, type CardMemory } from './CardControls.tsx'
import {
  DefaultBoxField,
  DefaultBoxSelect,
  FieldsOff,
  GroupField,
  UnsetNote,
  useFieldsOff,
} from './Field.tsx'
import { DiscardDialog } from './Dialog.tsx'
import { described } from './StrataServerForm.tsx'
import {
  shapeFewer,
  shapeNamed,
  shapeTakes,
  useMarkedOpen,
} from './strataShape.ts'
import { FrozenDelete, sendSave } from './serverSave.tsx'
import { DECIMAL_TEXT, decimalText } from './ModelProfileCards.tsx'
import { Icon } from './Icon.tsx'
import { useFieldErrors, type RefusalTable } from './refusal.ts'
import { NotConvergedBar } from './NotConverged.tsx'
import { sameFileValues } from './NameEdit.tsx'
import { RestartOffer, useRestartOffer } from './RestartOffer.tsx'
import { type SaveAnswer } from './save.ts'
import {
  SaveBar,
  useAsk,
  useDirtyReport,
  useSaveAlert,
  useSaveBarPadding,
  useWarnOnLeave,
  type SaveStatus,
} from './SaveBar.tsx'
import type { PageDelete } from './ServerForm.tsx'
import type { Session } from './session.ts'
import { SignInDialog, useSignInDialog } from './SignIn.tsx'
import { t } from './strings.ts'
import type { NotConvergedRow } from './unfit.ts'

/** The read the form takes: the revision the save sends back, the file's values
 * and whether the engine is installed (98.10). */
export type StrataModelDoc = {
  revision: string
  values: Record<string, string>
  engineAvailable: boolean
}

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
  'reasoning-effort',
] as const

/** The rows with a default box beside their text (98c.6); Shape (108c) is a
 * select behind its box, its text one of `SHAPES`. */
const NUMBER_KEYS = [
  'shape',
  'spec',
  'spec-min-p',
  'temperature',
  'top-p',
  'top-k',
  'min-p',
  'presence-penalty',
  'repetition-penalty',
] as const

/** The Shapes the select lists, and the one an untick from no key shows. */
const SHAPES = ['q4_lite', 'hy4', 'inkling2']

type TextKey = (typeof TEXT_KEYS)[number]
type NumberKey = (typeof NUMBER_KEYS)[number]
type Key = TextKey | NumberKey

/** The rows of the form, by the key the file names them with. */
type Draft = Record<TextKey, string> & Record<NumberKey, Boxed>

const KEYS: Key[] = [...TEXT_KEYS, ...NUMBER_KEYS]

/** The rows a shape may refuse, in page order (SH2c.8). */
const SHAPE_ORDER: Key[] = [
  'pack',
  'ple-gguf',
  'native-dense-gguf',
  'mtp',
  'expert-profile',
  'expert-profile-save',
  'spec',
  'spec-min-p',
]

/** The whole-number rows and their range (98c.6): the refusal names the range,
 * a row with no `max` names its minimum alone. */
const WHOLE: Partial<Record<NumberKey, { min: number; max?: number }>> = {
  spec: { min: 1 },
  'top-k': { min: 1, max: 64 },
}

/** The decimal rows: a float, with a decimal comma read as a point (the page's
 * float rule, ModelProfileCards.tsx). */
const DECIMAL: NumberKey[] = [
  'temperature',
  'presence-penalty',
  'repetition-penalty',
]

/** The share rows: a decimal from 0 to 1. */
const SHARE: NumberKey[] = ['spec-min-p', 'top-p', 'min-p']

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
  return DECIMAL.includes(key) || SHARE.includes(key)
    ? decimalText(text)
    : text.trim()
}

/** The error of an unticked number row's text (98c.6), `undefined` when it is a
 * number of the row's kind: a decimal, or a whole number. The ranges are the
 * manager's (98c.4), so a number out of range is sent and refused there. */
function numberError(key: NumberKey, text: string): string | undefined {
  const s = numberText(key, text)
  if (DECIMAL.includes(key) || SHARE.includes(key))
    return DECIMAL_TEXT.test(s)
      ? undefined
      : DECIMAL.includes(key)
        ? t('field-error-decimal')
        : t('field-error-share')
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
const REFUSALS: RefusalTable = {
  text: (key, args) => {
    switch (key) {
      case 'strata-model-key-missing':
        return t('api-strata-model-key-missing', ...args)
      case 'strata-shape-engine':
        return t('api-strata-shape-engine', ...args)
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
      default:
        return undefined
    }
  },
}

/** The keys of this page beside the shared ones of `saveAnswer`. */
function modelKey(key: string): SaveAnswer | undefined {
  switch (key) {
    case 'model-profile-changed-elsewhere':
      return { kind: 'changed-elsewhere' }
    case 'no-model-profile-named':
      return { kind: 'failed', text: t('api-no-model-profile-named') }
    default:
      return undefined
  }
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
        aria-describedby={[described(id, error, changed), notice?.id]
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

export default function StrataModelForm({
  id,
  doc,
  renewals,
  renames,
  pageDelete,
  onDirty,
  onReload,
  onRenewed,
  nameOf,
  onInstances,
}: {
  id: string
  doc: StrataModelDoc
  /** Raised by every sign-in that kept the page: a session-ended alert goes. */
  renewals: number
  /** The rename reads the page has taken (28 V2d.6). */
  renames: number
  /** The page's Delete, in the bar's group (22 D4.10). */
  pageDelete?: PageDelete
  /** Told whether the form holds unsaved changes; false when it goes. */
  onDirty: (dirty: boolean) => void
  /** Reads the file again, the edits discarded. */
  onReload: () => void
  /** A sign-in in the dialog: true when the edits belong to it and stay. */
  onRenewed: (session: Session) => boolean
  /** The name of an instance by its id, for the restart offer (16 17d.1a). */
  nameOf: (id: string) => string
  /** The app's instance list read again (16 17d.2a). */
  onInstances: () => void
}) {
  const fid = useId()
  const [loaded, setLoaded] = useState({
    revision: doc.revision,
    values: doc.values,
  })
  const [draft, setDraft] = useState(() => fromValues(doc.values))
  // A rename's fresh read (28 V2d.6): its revision is adopted only when its
  // values are the ones the form loaded.
  const [renamed, setRenamed] = useState(renames)
  if (renamed !== renames) {
    setRenamed(renames)
    if (sameFileValues(doc.values, loaded.values))
      setLoaded({ revision: doc.revision, values: loaded.values })
  }
  const { errors, set: setErrors, clear: clearError } = useFieldErrors<Key>()
  const [phase, setPhase] = useState<SaveStatus>('idle')
  // The rows the last save left unapplied (30 N2.1).
  const [unfit, setUnfit] = useState<NotConvergedRow[]>([])
  const offer = useRestartOffer()
  // A second Save while one runs sends nothing.
  const saving = useRef(false)
  const bar = useSaveBarPadding()
  const signInId = `${fid}-sign-in`
  const saveId = `${fid}-save`
  const askSignIn = useSignInDialog(signInId)
  // The restart offer's button that asked for the sign-in gets the focus back.
  const offerControl = useRef<string | null>(null)
  // The folding cards (98c.8): Model files open on a first arrival, the others
  // closed.
  const cardMemory: CardMemory = useCardMemory(
    'model-profile-strata',
    ['strata-model-files', 'strata-model-speculation', 'strata-model-sampling'],
    ['strata-model-speculation', 'strata-model-sampling'],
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
          text: t('strata-shape-not-taken', shape),
        }
      : undefined

  const sent = sendOf(draft)
  const was = sendOf(fromValues(loaded.values))
  const changedKeys = KEYS.filter((key) => sent[key] !== was[key])
  const dirty = changedKeys.length > 0
  const isChanged = (key: Key) => changedKeys.includes(key)

  useDirtyReport(dirty, onDirty)
  useWarnOnLeave(dirty)
  const alerts = useSaveAlert(
    renewals,
    dirty,
    phase === 'saving',
    Object.keys(errors).length > 0,
  )
  const element = (suffix: string) =>
    document.getElementById(`${fid}-${suffix}`)
  const askReload = useAsk(dirty, onReload, () => element('reload')?.focus())

  /** Focus on a row: its control, else its default box; its card opens first,
   * as a refusal may name a row in a folded card. */
  function focusField(key: Key) {
    cardMemory.open(cardOf(key))
    const control = element(`${key}-control`) as
      HTMLInputElement | HTMLSelectElement | null
    if (control !== null && !control.disabled) control.focus()
    else element(`${key}-box`)?.focus()
  }

  function edit<K extends Key>(key: K, value: Draft[K]) {
    setDraft((d) => ({ ...d, [key]: value }))
    clearError(key)
    setPhase((p) => (p === 'saving' ? p : 'idle'))
    offer.edited()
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

  function discard() {
    if (!dirty || saving.current) return
    setDraft(fromValues(loaded.values))
    setBasis({
      shape: shapeNamed(loaded.values.shape),
      draft: fromValues(loaded.values),
    })
    setErrors({})
    setPhase('idle')
    offer.discarded()
  }

  async function save() {
    if (!dirty || saving.current) return
    const failures = checks(draft)
    const refused = marked[0]
    if (refused !== undefined && failures.length === 0) {
      flushSync(() => {
        setErrors({ [refused]: t('api-strata-shape-key', refused, shape) })
        alerts.setAlert({ text: t('save-invalid') })
      })
      focusField(refused)
      return
    }
    if (failures.length > 0) {
      // Rendered first, so the focused control is announced with its error.
      flushSync(() => {
        setErrors(Object.fromEntries(failures))
        alerts.setAlert({ text: t('save-invalid') })
      })
      focusField(failures[0]![0])
      return
    }
    saving.current = true
    setErrors({})
    alerts.setAlert(null)
    setPhase('saving')
    offer.answer([])
    const sentDraft = draft
    const body = Object.fromEntries(changedKeys.map((key) => [key, sent[key]]))
    const answer = await sendSave(
      `/api/profiles/model/${encodeURIComponent(id)}`,
      loaded.revision,
      body,
      modelKey,
      REFUSALS,
    )
    saving.current = false
    if (answer.kind === 'saved') {
      const next: Record<string, string> = { ...loaded.values }
      for (const key of changedKeys) {
        const value = sent[key]
        if (value === null) delete next[key]
        else next[key] = value
      }
      setLoaded({ revision: answer.revision, values: next })
      // What the user typed while it ran is kept (33b).
      setDraft((d) => (d === sentDraft ? fromValues(next) : d))
      setBasis({ shape: shapeNamed(next.shape), draft: fromValues(next) })
      offer.answer(answer.restart)
      setUnfit(answer.unfit)
      setPhase(
        answer.restart.length > 0
          ? 'saved-restart-ids'
          : answer.running
            ? 'saved-restart'
            : answer.unfit.length > 0
              ? 'saved-unfit'
              : 'saved',
      )
      return
    }
    setPhase('idle')
    switch (answer.kind) {
      case 'signed-out':
        alerts.sessionEnded(false)
        return
      case 'revoked':
        alerts.sessionEnded(true)
        return
      case 'changed-elsewhere':
        alerts.setAlert({
          text: t('api-server-changed-elsewhere'),
          action: 'reload',
        })
        return
      case 'refused': {
        // A key the shape refuses that this page draws no row for marks the
        // Shape row (SH2c.10).
        const named = KEYS.find((key) => key === answer.field)
        const field =
          answer.key === 'strata-shape-key' &&
          (named === undefined || !shown(named))
            ? 'shape'
            : named
        flushSync(() => {
          alerts.setAlert({ text: t('save-refused', answer.text) })
          if (field !== undefined) setErrors({ [field]: answer.text })
        })
        if (field !== undefined) focusField(field)
        return
      }
      case 'failed':
        alerts.setAlert({ text: answer.text })
    }
  }

  /** A sign-in in the bar's dialog: the page stays only for the same user. */
  function signedIn(session: Session) {
    if (!onRenewed(session)) return
    alerts.setAlert(null)
    const control = offerControl.current
    offerControl.current = null
    askSignIn.close(control ?? saveId)
  }

  // While the offer stands and nothing is edited, its sentence names the
  // instances still to restart (56 RO.2, RO.3).
  const status: SaveStatus =
    phase === 'saving'
      ? phase
      : dirty
        ? 'unsaved'
        : offer.ids.length > 0
          ? offer.pending.length > 0
            ? 'saved-restart-ids'
            : 'idle'
          : phase
  // The pack and the model file are what an instance cannot start without
  // (98c.3): the notice stands while either is unnamed, as the draft says.
  const own = shapeFewer(shape)
  const incomplete = own
    ? draft.native.trim() === '' || draft.tokenizer.trim() === ''
    : draft.pack.trim() === '' || draft.native.trim() === ''
  // An engine no longer installed (98.10): every field reads, none changes, and
  // the Save bar is not drawn; Delete stays.
  const frozen = doc.engineAvailable === false
  const v = draft

  return (
    <FieldsOff.Provider value={frozen}>
      {incomplete && (
        <p className="notice">
          <Icon name="triangle-alert" />
          {own
            ? t('strata-model-incomplete-own')
            : t('strata-model-incomplete')}
        </p>
      )}
      <Card
        title={t('strata-model-files')}
        open={cards.isOpen('strata-model-files')}
        onToggle={() => cards.toggle('strata-model-files')}
        bodyId={`${fid}-files`}
      >
        <DefaultBoxSelect
          id={`${fid}-shape`}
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
          label={t('strata-model-arch')}
          hint={t('strata-model-arch-hint')}
          error={errors.arch}
          changed={isChanged('arch')}
          value={v.arch}
          placeholder={t('strata-model-arch-placeholder')}
          onChange={(value) => edit('arch', value)}
        />
        {shown('pack') && (
          <TextRow
            id={`${fid}-pack`}
            label={t('strata-model-pack')}
            hint={
              own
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
        <TextRow
          id={`${fid}-native`}
          label={t('strata-model-native')}
          hint={t('strata-model-native-hint')}
          error={errors.native}
          changed={isChanged('native')}
          value={v.native}
          placeholder={t('strata-model-native-placeholder')}
          onChange={(value) => edit('native', value)}
        />
        {shown('ple-gguf') && (
          <TextRow
            id={`${fid}-ple-gguf`}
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
          label={t('strata-model-tokenizer')}
          hint={
            own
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
          label={t('strata-model-mmproj')}
          hint={t('strata-model-mmproj-hint')}
          error={errors.mmproj}
          changed={isChanged('mmproj')}
          value={v.mmproj}
          placeholder={t('strata-model-mmproj-placeholder')}
          onChange={(value) => edit('mmproj', value)}
        />
      </Card>
      {(shown('spec') || shown('spec-min-p')) && (
        <Card
          title={t('strata-model-speculation')}
          open={cards.isOpen('strata-model-speculation')}
          onToggle={() => cards.toggle('strata-model-speculation')}
          bodyId={`${fid}-speculation`}
        >
          {shown('spec') && (
            <DefaultBoxField
              id={`${fid}-spec`}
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
      <Card
        title={t('strata-model-sampling')}
        open={cards.isOpen('strata-model-sampling')}
        onToggle={() => cards.toggle('strata-model-sampling')}
        bodyId={`${fid}-sampling`}
      >
        <DefaultBoxField
          id={`${fid}-temperature`}
          label={t('strata-model-temperature')}
          hint={t('strata-model-sampling-hint')}
          error={errors.temperature}
          changed={isChanged('temperature')}
          box={t('option-default')}
          ticked={v.temperature.ticked}
          text={boxText(v.temperature)}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('temperature')}
          onText={text('temperature')}
        />
        <DefaultBoxField
          id={`${fid}-top-p`}
          label={t('strata-model-top-p')}
          hint={undefined}
          error={errors['top-p']}
          changed={isChanged('top-p')}
          box={t('option-default')}
          ticked={v['top-p'].ticked}
          text={boxText(v['top-p'])}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('top-p')}
          onText={text('top-p')}
        />
        <DefaultBoxField
          id={`${fid}-top-k`}
          label={t('strata-model-top-k')}
          hint={undefined}
          error={errors['top-k']}
          changed={isChanged('top-k')}
          box={t('option-default')}
          ticked={v['top-k'].ticked}
          text={boxText(v['top-k'])}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('top-k')}
          onText={text('top-k')}
        />
        <DefaultBoxField
          id={`${fid}-min-p`}
          label={t('strata-model-min-p')}
          hint={undefined}
          error={errors['min-p']}
          changed={isChanged('min-p')}
          box={t('option-default')}
          ticked={v['min-p'].ticked}
          text={boxText(v['min-p'])}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('min-p')}
          onText={text('min-p')}
        />
        <DefaultBoxField
          id={`${fid}-presence-penalty`}
          label={t('strata-model-presence')}
          hint={undefined}
          error={errors['presence-penalty']}
          changed={isChanged('presence-penalty')}
          box={t('option-default')}
          ticked={v['presence-penalty'].ticked}
          text={boxText(v['presence-penalty'])}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('presence-penalty')}
          onText={text('presence-penalty')}
        />
        <DefaultBoxField
          id={`${fid}-repetition-penalty`}
          label={t('strata-model-repetition')}
          hint={undefined}
          error={errors['repetition-penalty']}
          changed={isChanged('repetition-penalty')}
          box={t('option-default')}
          ticked={v['repetition-penalty'].ticked}
          text={boxText(v['repetition-penalty'])}
          numeric
          words={t('field-default-words-card')}
          onTick={tick('repetition-penalty')}
          onText={text('repetition-penalty')}
        />
        <TextRow
          id={`${fid}-reasoning-effort`}
          label={t('strata-model-effort')}
          hint={t('strata-model-effort-hint')}
          error={errors['reasoning-effort']}
          changed={isChanged('reasoning-effort')}
          value={v['reasoning-effort']}
          placeholder={t('strata-model-effort-placeholder')}
          onChange={(value) => edit('reasoning-effort', value)}
        />
      </Card>
      {frozen ? (
        <FrozenDelete pageDelete={pageDelete} />
      ) : (
        <SaveBar
          bar={bar}
          status={status}
          alert={alerts.alert}
          dirty={dirty}
          saving={phase === 'saving'}
          reloadId={`${fid}-reload`}
          onReload={
            alerts.alert?.action === 'reload' ? askReload.press : undefined
          }
          signInId={signInId}
          onSignIn={
            alerts.alert?.action === 'sign-in' ? askSignIn.open : undefined
          }
          saveId={saveId}
          onDiscard={discard}
          onSave={save}
          deleteId={pageDelete?.id}
          deleteLabel={pageDelete?.label}
          onDelete={pageDelete?.onOpen}
          deleteDisabled={pageDelete?.disabled}
          deleteExpanded={pageDelete?.expanded}
          deleteHint={pageDelete?.reason}
          deleteReasonId={pageDelete?.reasonId}
          restartNames={offer.pending.map((one) => nameOf(one)).join(', ')}
        >
          {phase.startsWith('saved') && (
            <NotConvergedBar rows={unfit} nameOf={nameOf} />
          )}
          {!dirty && offer.ids.length > 0 && (
            <RestartOffer
              ids={offer.ids}
              sent={offer.sent}
              nameOf={nameOf}
              renewals={renewals}
              onChanged={onInstances}
              onSent={offer.sentOne}
              onSignIn={(control) => {
                offerControl.current = control
                askSignIn.open()
              }}
            />
          )}
          {pageDelete?.children}
        </SaveBar>
      )}
      {askReload.asking && (
        <DiscardDialog onKeep={askReload.keep} onDiscard={askReload.confirm} />
      )}
      {askSignIn.asking && (
        <SignInDialog onSignedIn={signedIn} onClose={() => askSignIn.close()} />
      )}
    </FieldsOff.Provider>
  )
}
