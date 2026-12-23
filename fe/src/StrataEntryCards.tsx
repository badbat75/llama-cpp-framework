// The Strata configuration page's cards (fe/briefs/98d-strata-configuration.md,
// section 2): Placement, Context and memory, Picture reader and Adaptive experts,
// the rows of a Strata entry in the brief's order. InstanceProfileModelEntry.tsx's
// Content draws them for an entry whose engine is strata, in place of the
// llama.cpp cards; the draft, the boxes, the name and the Save stay Content's.
// The pure helpers here say what each row sends (null for a row at its default,
// else its text, trimmed: 98d.2), and what the page's Save sends for the rows
// that changed.
import { useId } from 'react'
import { boxText, boxedFrom, type Boxed } from './boxed.ts'
import Card from './Card.tsx'
import type { CardMemory } from './CardControls.tsx'
import {
  DefaultBoxField,
  DefaultBoxSelect,
  UnsetNote,
  useFieldsOff,
} from './Field.tsx'
import type { ModelFacts } from './api.ts'
import type { GpuProbe } from './GpuSplit.tsx'
import { fieldId } from './ModelProfileCards.tsx'
import {
  StrataGpus,
  StrataLayerSplit,
  cardList,
  evenSplit,
  layerCount,
} from './StrataPlacement.tsx'
import { SelectRow } from './StrataServerForm.tsx'
import {
  shapeEmits,
  shapeKv,
  shapeTakes,
  useMarkedOpen,
} from './strataShape.ts'
import { t } from './strings.ts'

/** The cards, each with the rows it holds in the brief's table order (98d.2). */
const CARD_ROWS: Record<string, readonly string[]> = {
  'strata-entry-placement': ['gpu', 'layer-split', 'replicas'],
  'strata-entry-memory': [
    'max-context',
    'kv',
    'prefill',
    'expert-cache',
    'vram-reserve-mib',
    'conversation-cache-mib',
    'conversation-cache-slots',
    'conversation-cache-min-free-mib',
    'ram-gib',
    'mmap-experts',
  ],
  'strata-entry-vision': ['vision'],
  'strata-entry-adaptive': ['adapt-every', 'adapt-swaps'],
}

/** The cards in page order; Adaptive experts is closed on a first arrival. */
export const STRATA_CARDS = Object.keys(CARD_ROWS)

/** Every row of the page, in card order. */
export const STRATA_ROWS: string[] = Object.values(CARD_ROWS).flat()

/** The rows with a Default box (98d.2, 108c): unticked, their text is sent. */
const NUMBER_ROWS = [
  'layer-split',
  'replicas',
  'expert-cache',
  'max-context',
  'kv',
  'prefill',
  'mmap-experts',
  'vram-reserve-mib',
  'conversation-cache-mib',
  'conversation-cache-slots',
  'conversation-cache-min-free-mib',
  'ram-gib',
  'adapt-every',
  'adapt-swaps',
]

/** What a row shows when the file has no key for it: the Picture reader's off;
 * any other is ''. */
const SHOWN_DEFAULT: Record<string, string> = { vision: 'off' }

/** The engine's own default of a select row behind a Default box (108c): what
 * the select shows while ticked, and holds when unticked with no text. */
const SELECT_DEFAULT: Record<string, string> = {
  kv: 'fp16',
  'mmap-experts': 'false',
}

/** The default number a ticked number row shows, and an untick starts at (108d). */
const NUMBER_DEFAULT: Record<string, string> = {
  'max-context': '4096',
  'vram-reserve-mib': '700',
  'conversation-cache-slots': '4',
  'conversation-cache-min-free-mib': '2560',
  'ram-gib': '0',
}

/** The defaults `nemochonk`'s engine has of its own (brief 126). */
const NEMOCHONK_DEFAULT: Record<string, string> = {
  'max-context': '8192',
  'conversation-cache-slots': '12',
}

/** The words a ticked row shows where its default is a behaviour (108d). */
const DEFAULT_WORDS: Record<string, () => string> = {
  replicas: () => t('field-default-words-off'),
  'conversation-cache-mib': () => t('field-default-words-conv-mib'),
  'adapt-every': () => t('field-default-words-engine'),
  'adapt-swaps': () => t('field-default-words-engine'),
}

/** The card a row sits on: a focus move opens it first (23 K.6). */
export function strataCardOf(key: string): string | undefined {
  return STRATA_CARDS.find((card) => CARD_ROWS[card]!.includes(key))
}

/** The text a select or text row shows: the file's value, else its default. */
function shownOf(key: string, values: Record<string, string>): string {
  return values[key] ?? SHOWN_DEFAULT[key] ?? ''
}

/** The Default boxes of the number rows, from the file's values (98d.2): an
 * absent key is the box ticked. */
export function strataBoxedOf(
  values: Record<string, string>,
): Record<string, Boxed> {
  return Object.fromEntries(
    NUMBER_ROWS.map((key) => [
      key,
      // A file `auto` is the Layer split's default: its box ticked (SG109.10).
      key === 'layer-split' && (values[key] ?? '').trim() === 'auto'
        ? { ticked: true, text: '' }
        : boxedFrom(values[key]),
    ]),
  )
}

/** What a save adds for the Layer split: null for a key the file holds while
 * fewer than two cards are checked, the field being gone (SG109.6). */
export function strataDropped(
  draft: Record<string, string>,
  loaded: Record<string, string>,
  changes: Record<string, string | null>,
): Record<string, string | null> {
  const cards = cardList(draft.gpu)
  return cards !== null &&
    cards.length < 2 &&
    loaded['layer-split'] !== undefined &&
    !('layer-split' in changes)
    ? { 'layer-split': null }
    : {}
}

/** The text a row holds now that would be sent: an unticked box's text (a
 * select with no text holds its default), '' for a ticked box. */
function heldText(key: string, boxed: Record<string, Boxed>): string {
  const b = boxed[key]
  return b === undefined || b.ticked ? '' : b.text.trim()
}

/** The refusal of a row the shape's program does not take that holds a value
 * (SH2c.8): the row, its words in the manager's order of args. Null while the
 * shape is unknown. */
function shapeRefusal(
  key: string,
  shape: string | null,
  boxed: Record<string, Boxed>,
  gpu: string | undefined,
): string | undefined {
  if (shape === null) return undefined
  // Fewer than two cards: no Layer split row, and the Save drops the key.
  if (key === 'layer-split' && (cardList(gpu)?.length ?? 0) < 2)
    return undefined
  const value = heldText(key, boxed)
  if (key === 'kv' && shapeTakes(shape, key))
    return value !== '' && !shapeKv(shape).includes(value)
      ? t('api-strata-kv-value', value, shape)
      : undefined
  return !shapeTakes(shape, key) && shapeEmits(key, value)
    ? t('api-strata-shape-key', key, shape)
    : undefined
}

/** The refusals of the page's own check, by row in page order (SH2c.8). */
export function strataShapeMarks(
  shape: string | null,
  boxed: Record<string, Boxed>,
  gpu: string | undefined,
): [string, string][] {
  return STRATA_ROWS.flatMap((key) => {
    const text = shapeRefusal(key, shape, boxed, gpu)
    return text === undefined ? [] : [[key, text] as [string, string]]
  })
}

/** The settings the picked model does not take, by row, with the value the row
 * holds, else the file's (CM128.6). `projector`: it has a picture projector. */
export function strataRemoved(
  shape: string | null,
  projector: boolean,
  draft: Record<string, string>,
  boxed: Record<string, Boxed>,
  loaded: Record<string, string>,
): [string, string][] {
  return [...STRATA_ROWS, 'expert-profile-learn'].flatMap(
    (key): [string, string][] => {
      const held = NUMBER_ROWS.includes(key)
        ? heldText(key, boxed)
        : (draft[key] ?? '')
      const file = loaded[key] ?? ''
      let gone: string | undefined
      if (key === 'vision') {
        if (!projector) gone = [held, file].find((v) => v !== '' && v !== 'off')
      } else if (shape === null) {
        return []
      } else if (key === 'kv' && shapeTakes(shape, key)) {
        if (held !== '' && !shapeKv(shape).includes(held)) gone = held
      } else if (!shapeTakes(shape, key)) {
        gone = [held, file].find((v) => shapeEmits(key, v))
      }
      return gone === undefined ? [] : [[key, gone]]
    },
  )
}

/** A removed setting's row label and the words its value shows (CM128.6). */
export function strataRemovedText(key: string, value: string): string {
  const labels: Record<string, () => string> = {
    'layer-split': () => t('strata-entry-layer-split'),
    'max-context': () => t('strata-entry-context'),
    kv: () => t('strata-entry-kv'),
    prefill: () => t('strata-entry-prefill'),
    'expert-cache': () => t('strata-entry-expert-cache'),
    'vram-reserve-mib': () => t('strata-entry-reserve'),
    'conversation-cache-mib': () => t('strata-entry-conv-mib'),
    'conversation-cache-slots': () => t('strata-entry-conv-slots'),
    'conversation-cache-min-free-mib': () => t('strata-entry-min-free'),
    'ram-gib': () => t('strata-entry-ram-gib'),
    'mmap-experts': () => t('strata-entry-mmap'),
    'adapt-every': () => t('strata-entry-adapt-every'),
    'adapt-swaps': () => t('strata-entry-adapt-swaps'),
    vision: () => t('strata-entry-vision-label'),
    'expert-profile-learn': () => t('strata-entry-learn'),
  }
  const words: Record<string, () => string> = {
    'vision cpu': () => t('strata-vision-cpu'),
    'vision gpu': () => t('strata-vision-gpu'),
    'mmap-experts true': () => t('option-on'),
    'expert-profile-learn on': () => t('option-on'),
  }
  return `${labels[key]?.() ?? key} ${words[`${key} ${value}`]?.() ?? value}`
}

/** What a row sends: null for a row at its default, else its text (trimmed). */
function sendOf(
  key: string,
  values: Record<string, string>,
  boxed: Record<string, Boxed>,
): string | null {
  if (NUMBER_ROWS.includes(key)) {
    const b = boxed[key]
    return b === undefined || b.ticked
      ? null
      : b.text.trim() || SELECT_DEFAULT[key] || null
  }
  const shown = shownOf(key, values).trim()
  // The Picture reader's default is off, which the file leaves out (98d.3).
  return shown === '' || (key === 'vision' && shown === 'off') ? null : shown
}

/** The rows the Save sends for a Strata entry: each row whose send differs from
 * what the file holds, null for a row put back to its default. */
export function strataChanged(
  draft: Record<string, string>,
  boxed: Record<string, Boxed>,
  loaded: Record<string, string>,
): Record<string, string | null> {
  const loadedBoxed = strataBoxedOf(loaded)
  const out: Record<string, string | null> = {}
  for (const key of STRATA_ROWS) {
    const sent = sendOf(key, draft, boxed)
    // An unticked text box left empty is a change from a key the file lacks
    // (108b): it marks the field and sends the key's removal.
    const flipped =
      key === 'prefill' && boxed[key]?.ticked !== loadedBoxed[key]?.ticked
    if (flipped || sent !== sendOf(key, loaded, loadedBoxed)) out[key] = sent
  }
  return out
}

/** The Strata configuration's cards. The Picture reader is read only, and
 * disabled, while the model profile has no projector file (98d.3); a line says
 * why and links to the model profile. */
export default function StrataEntryCards({
  values,
  boxed,
  changes,
  errors,
  projector,
  shape,
  removing,
  loaded,
  probe,
  backend,
  facts,
  modelName,
  modelHref,
  cards: cardMemory,
  onEdit,
  onTick,
  onBoxText,
}: {
  values: Record<string, string>
  boxed: Record<string, Boxed>
  /** The rows the Save would send: the changed ones are marked. */
  changes: Record<string, string | null>
  errors: Partial<Record<string, string>>
  /** Whether the model profile sets its projector file (`mmproj`). */
  projector: boolean
  /** The model's shape, `default` for none; null: the read failed (SH2c.9). */
  shape: string | null
  /** Another model is picked: Save removes what its shape refuses (CM128.6). */
  removing: boolean
  /** What the file holds: a row the shape refuses stays while it held a value. */
  loaded: Record<string, string>
  /** The node's probe (null: the read failed), the server profile's backend
   * ('' unknown) and the model file's facts (null: none): brief 109. */
  probe: GpuProbe | null
  backend: string
  facts: ModelFacts | null
  /** The model profile's name, and its page, for the line that says why. */
  modelName: string
  modelHref: string
  cards: CardMemory
  onEdit: (key: string, value: string) => void
  onTick: (key: string, ticked: boolean) => void
  onBoxText: (key: string, text: string) => void
}) {
  const fid = useId()
  const off = useFieldsOff(undefined)
  // A card holding a marked row is open (SH2c.4a).
  const cards = useMarkedOpen(cardMemory, [
    ...new Set(
      strataShapeMarks(shape, boxed, values.gpu).map(([key]) =>
        strataCardOf(key)!,
      ),
    ),
  ])
  const box = (key: string): Boxed => boxed[key] ?? boxedFrom(undefined)
  /** Whether a row is drawn: the shape takes it, or the file held a value. */
  const shown = (key: string) =>
    shape === null ||
    shapeTakes(shape, key) ||
    shapeEmits(key, loaded[key] ?? '')
  /** The notice of a row the shape refuses that holds a value (SH2c.4, SH2c.6). */
  // The error replaces the notice while the row is invalid (SH2c.14).
  const notice = (key: string) =>
    shapeRefusal(key, shape, boxed, values.gpu) === undefined ||
    errors[key] !== undefined
      ? undefined
      : {
          id: `${fieldId(key)}-shape`,
          text:
            key === 'kv' && shapeTakes(shape!, key)
              ? removing
                ? t('strata-shape-kv-reset', shape!, heldText(key, boxed))
                : t('strata-shape-kv-not-taken', shape!, heldText(key, boxed))
              : removing
                ? t('strata-shape-removed', shape!)
                : t('strata-shape-not-taken-default', shape!),
        }
  const noticeLine = (key: string) => {
    const n = notice(key)
    return n === undefined ? undefined : <UnsetNote id={n.id} text={n.text} />
  }

  const selectRow = (
    key: string,
    label: string,
    hint: string,
    options: { value: string; text: string }[],
    disabled = false,
  ) => (
    <SelectRow
      id={fieldId(key)}
      label={label}
      hint={hint}
      error={errors[key]}
      changed={key in changes}
      value={shownOf(key, values)}
      options={options}
      onChange={(value) => onEdit(key, value)}
      disabled={off || disabled}
    />
  )

  const boxedSelect = (
    key: string,
    label: string,
    hint: string,
    options: { value: string; text: string }[],
  ) => (
    <DefaultBoxSelect
      id={fieldId(key)}
      label={label}
      hint={hint}
      error={errors[key]}
      changed={key in changes}
      box={t('field-default')}
      ticked={box(key).ticked}
      value={box(key).text || SELECT_DEFAULT[key]!}
      known={
        key === 'kv' && shape !== 'default' && shape !== null
          ? undefined
          : SELECT_DEFAULT[key]
      }
      emptyText={t('field-default-words-engine')}
      notice={notice(key)}
      options={options}
      disabled={off || undefined}
      onTick={(ticked) => onTick(key, ticked)}
      onChange={(text) => onBoxText(key, text)}
    />
  )

  const nemochonk = shape === 'nemochonk'
  const defaults = nemochonk
    ? { ...NUMBER_DEFAULT, ...NEMOCHONK_DEFAULT }
    : NUMBER_DEFAULT

  /** Unticking from no text starts at the default number the row shows (108d). */
  const tickRow = (key: string, ticked: boolean) => {
    onTick(key, ticked)
    if (!ticked && box(key).text === '' && defaults[key] !== undefined)
      onBoxText(key, defaults[key])
  }

  const numberRow = (
    key: string,
    label: string,
    hint: string,
    unit?: string,
    /** A line under the row while the shape takes it. */
    note?: { id: string; text: string },
  ) => (
    <DefaultBoxField
      id={fieldId(key)}
      label={label}
      hint={hint}
      error={errors[key]}
      changed={key in changes}
      box={t('option-default')}
      ticked={box(key).ticked}
      text={box(key).ticked ? (defaults[key] ?? '') : box(key).text}
      words={
        nemochonk && key === 'conversation-cache-mib'
          ? t('field-default-words-off')
          : DEFAULT_WORDS[key]?.()
      }
      after={
        noticeLine(key) ??
        (note === undefined ? undefined : (
          <UnsetNote id={note.id} text={note.text} />
        ))
      }
      sectionNoteId={notice(key)?.id ?? note?.id}
      numeric
      // Ticked words ("off") take no unit.
      unit={
        nemochonk && key === 'conversation-cache-mib' && box(key).ticked
          ? undefined
          : unit
      }
      onTick={(ticked) => tickRow(key, ticked)}
      onText={(text) => onBoxText(key, text)}
    />
  )

  /** A card checked, unchecked or moved: the `gpu` text. With the Layer split
   * unticked, a change of the cards redraws its boundaries at the even split
   * (SG109.10); a move keeps them, they belong to positions. */
  const setGpu = (text: string) => {
    onEdit('gpu', text)
    const was = cardList(values.gpu) ?? []
    const now = cardList(text) ?? []
    const split = box('layer-split')
    if (split.ticked || was.length === now.length) return
    const layers = layerCount(facts)
    onBoxText(
      'layer-split',
      now.length < 2 || layers === null
        ? ''
        : evenSplit(layers, now.length).join(','),
    )
  }

  const ramGib = heldText('ram-gib', boxed)
  const ramFills =
    nemochonk && /^\d+$/.test(ramGib) && Number(ramGib) > 0
      ? {
          id: `${fieldId('ram-gib')}-fills`,
          text: t('strata-entry-ram-gib-fills'),
        }
      : undefined

  const expertMax =
    facts !== null && facts.moe && facts.expertCount > 0
      ? (layerCount(facts) ?? 0) * facts.expertCount
      : 0

  return (
    <>
      <Card
        title={t('strata-entry-placement')}
        open={cards.isOpen('strata-entry-placement')}
        onToggle={() => cards.toggle('strata-entry-placement')}
        bodyId={`${fid}-placement`}
      >
        <StrataGpus
          probe={probe}
          backend={backend}
          value={shownOf('gpu', values)}
          error={errors.gpu}
          changed={'gpu' in changes}
          onChange={setGpu}
          oneCard={nemochonk}
        />
        {shown('layer-split') && (cardList(values.gpu)?.length ?? 0) >= 2 && (
          <StrataLayerSplit
            cards={cardList(values.gpu)!}
            facts={facts}
            box={box('layer-split')}
            error={errors['layer-split']}
            changed={'layer-split' in changes}
            notice={notice('layer-split')}
            onTick={(ticked) => onTick('layer-split', ticked)}
            onText={(text) => onBoxText('layer-split', text)}
          />
        )}
        {numberRow(
          'replicas',
          t('strata-entry-replicas'),
          t('strata-entry-replicas-hint'),
        )}
      </Card>
      <Card
        title={t('strata-entry-memory')}
        open={cards.isOpen('strata-entry-memory')}
        onToggle={() => cards.toggle('strata-entry-memory')}
        bodyId={`${fid}-memory`}
      >
        {numberRow(
          'max-context',
          t('strata-entry-context'),
          nemochonk
            ? t('strata-entry-context-hint-nemochonk')
            : t('strata-entry-context-hint'),
          'tokens',
        )}
        {shown('kv') &&
          boxedSelect(
            'kv',
            t('strata-entry-kv'),
            t('strata-entry-kv-hint'),
            shapeKv(shape ?? 'default').map((value) => ({
              value,
              text: value,
            })),
          )}
        {shown('prefill') && (
          <DefaultBoxField
            id={fieldId('prefill')}
            label={t('strata-entry-prefill')}
            hint={t('strata-entry-prefill-hint')}
            error={errors.prefill}
            changed={'prefill' in changes}
            box={t('field-default')}
            ticked={box('prefill').ticked}
            text={boxText(box('prefill'))}
            words={t('field-default-words-engine')}
            after={noticeLine('prefill')}
            sectionNoteId={notice('prefill')?.id}
            narrow
            onTick={(ticked) => onTick('prefill', ticked)}
            onText={(text) => onBoxText('prefill', text)}
          />
        )}
        {shown('expert-cache') && (
          <DefaultBoxField
            id={fieldId('expert-cache')}
            label={t('strata-entry-expert-cache')}
            hint={t('strata-entry-expert-cache-hint')}
            error={errors['expert-cache']}
            changed={'expert-cache' in changes}
            box={t('option-default')}
            ticked={box('expert-cache').ticked}
            text={box('expert-cache').ticked ? '0' : box('expert-cache').text}
            after={noticeLine('expert-cache')}
            sectionNoteId={notice('expert-cache')?.id}
            numeric
            range={
              expertMax > 0
                ? {
                    max: expertMax,
                    atDefault: 0,
                    idle: Math.round(expertMax / 2),
                    park: 'auto',
                    ends: true,
                    valueText: (value, state) =>
                      state === 'default'
                        ? t('strata-entry-expert-none')
                        : state === 'parked'
                          ? t('strata-entry-expert-auto')
                          : t(
                              'strata-entry-expert-valuetext',
                              `${value}`,
                              `${expertMax}`,
                            ),
                  }
                : undefined
            }
            onTick={(ticked) => onTick('expert-cache', ticked)}
            onText={(text) => onBoxText('expert-cache', text)}
          />
        )}
        {shown('vram-reserve-mib') &&
          numberRow(
            'vram-reserve-mib',
            t('strata-entry-reserve'),
            t('strata-entry-reserve-hint'),
            'MiB',
          )}
        {shown('conversation-cache-mib') &&
          numberRow(
            'conversation-cache-mib',
            t('strata-entry-conv-mib'),
            nemochonk
              ? t('strata-entry-conv-mib-hint-nemochonk')
              : t('strata-entry-conv-mib-hint'),
            'MiB',
          )}
        {shown('conversation-cache-slots') &&
          numberRow(
            'conversation-cache-slots',
            t('strata-entry-conv-slots'),
            nemochonk
              ? t('strata-entry-conv-slots-hint-nemochonk')
              : t('strata-entry-conv-slots-hint'),
          )}
        {shown('conversation-cache-min-free-mib') &&
          numberRow(
            'conversation-cache-min-free-mib',
            t('strata-entry-min-free'),
            t('strata-entry-min-free-hint'),
            'MiB',
          )}
        {shown('ram-gib') &&
          numberRow(
            'ram-gib',
            t('strata-entry-ram-gib'),
            t('strata-entry-ram-gib-hint'),
            'GiB',
            ramFills,
          )}
        {shown('mmap-experts') &&
          boxedSelect(
            'mmap-experts',
            t('strata-entry-mmap'),
            t('strata-entry-mmap-hint'),
            [
              { value: 'true', text: t('option-on') },
              { value: 'false', text: t('option-off') },
            ],
          )}
      </Card>
      <Card
        title={t('strata-entry-vision')}
        open={cards.isOpen('strata-entry-vision')}
        onToggle={() => cards.toggle('strata-entry-vision')}
        bodyId={`${fid}-vision`}
      >
        {selectRow(
          'vision',
          t('strata-entry-vision-label'),
          t('strata-entry-vision-hint'),
          [
            { value: 'off', text: t('strata-vision-off') },
            { value: 'cpu', text: t('strata-vision-cpu') },
            { value: 'gpu', text: t('strata-vision-gpu') },
          ],
          !projector,
        )}
        {!projector && (
          <p className="field-elsewhere">
            <span>{t('strata-entry-vision-needs')}</span>{' '}
            <a href={modelHref}>{modelName}</a>
          </p>
        )}
      </Card>
      {(shown('adapt-every') || shown('adapt-swaps')) && (
        <Card
          title={t('strata-entry-adaptive')}
          open={cards.isOpen('strata-entry-adaptive')}
          onToggle={() => cards.toggle('strata-entry-adaptive')}
          bodyId={`${fid}-adaptive`}
        >
          {shown('adapt-every') &&
            numberRow(
              'adapt-every',
              t('strata-entry-adapt-every'),
              t('strata-entry-adapt-every-hint'),
            )}
          {shown('adapt-swaps') &&
            numberRow(
              'adapt-swaps',
              t('strata-entry-adapt-swaps'),
              t('strata-entry-adapt-swaps-hint'),
            )}
        </Card>
      )}
    </>
  )
}
