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
import { DefaultBoxField, useFieldsOff } from './Field.tsx'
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
import { TextRow } from './StrataModelForm.tsx'
import { SelectRow } from './StrataServerForm.tsx'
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
    'mmap-experts',
  ],
  'strata-entry-vision': ['vision'],
  'strata-entry-adaptive': ['adapt-every', 'adapt-swaps'],
}

/** The cards in page order; Adaptive experts is closed on a first arrival. */
export const STRATA_CARDS = Object.keys(CARD_ROWS)

/** Every row of the page, in card order. */
export const STRATA_ROWS: string[] = Object.values(CARD_ROWS).flat()

/** The rows with a Default box and a number (98d.2): unticked, their text is sent. */
const NUMBER_ROWS = [
  'layer-split',
  'replicas',
  'expert-cache',
  'max-context',
  'vram-reserve-mib',
  'conversation-cache-mib',
  'conversation-cache-slots',
  'adapt-every',
  'adapt-swaps',
]

/** What a row shows when the file has no key for it: the engine's default word
 * (the KV cache format's int8, the Picture reader's off); any other is ''. */
const SHOWN_DEFAULT: Record<string, string> = { kv: 'int8', vision: 'off' }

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

/** What a row sends: null for a row at its default, else its text (trimmed). */
function sendOf(
  key: string,
  values: Record<string, string>,
  boxed: Record<string, Boxed>,
): string | null {
  if (NUMBER_ROWS.includes(key)) {
    const b = boxed[key]
    return b === undefined || b.ticked ? null : b.text.trim() || null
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
    if (sent !== sendOf(key, loaded, loadedBoxed)) out[key] = sent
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
  probe,
  backend,
  facts,
  modelName,
  modelHref,
  cards,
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
  const box = (key: string): Boxed => boxed[key] ?? boxedFrom(undefined)

  const textRow = (
    key: string,
    label: string,
    hint: string,
    placeholder: string,
  ) => (
    <TextRow
      id={fieldId(key)}
      label={label}
      hint={hint}
      error={errors[key]}
      changed={key in changes}
      value={shownOf(key, values)}
      placeholder={placeholder}
      onChange={(value) => onEdit(key, value)}
    />
  )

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

  const numberRow = (
    key: string,
    label: string,
    hint: string,
    unit?: string,
  ) => (
    <DefaultBoxField
      id={fieldId(key)}
      label={label}
      hint={hint}
      error={errors[key]}
      changed={key in changes}
      box={t('option-default')}
      ticked={box(key).ticked}
      text={boxText(box(key))}
      numeric
      unit={unit}
      onTick={(ticked) => onTick(key, ticked)}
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
        />
        {cardList(values.gpu) !== null && cardList(values.gpu)!.length >= 2 && (
          <StrataLayerSplit
            cards={cardList(values.gpu)!}
            facts={facts}
            box={box('layer-split')}
            error={errors['layer-split']}
            changed={'layer-split' in changes}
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
          t('strata-entry-context-hint'),
          'tokens',
        )}
        {selectRow('kv', t('strata-entry-kv'), t('strata-entry-kv-hint'), [
          { value: '', text: t('option-default') },
          { value: 'int8', text: 'int8' },
          { value: 'q4_0', text: 'q4_0' },
          { value: 'k8v4', text: 'k8v4' },
          { value: 'fp16', text: 'fp16' },
        ])}
        {textRow(
          'prefill',
          t('strata-entry-prefill'),
          t('strata-entry-prefill-hint'),
          'auto',
        )}
        <DefaultBoxField
          id={fieldId('expert-cache')}
          label={t('strata-entry-expert-cache')}
          hint={t('strata-entry-expert-cache-hint')}
          error={errors['expert-cache']}
          changed={'expert-cache' in changes}
          box={t('option-default')}
          ticked={box('expert-cache').ticked}
          text={box('expert-cache').ticked ? '0' : box('expert-cache').text}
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
        {numberRow(
          'vram-reserve-mib',
          t('strata-entry-reserve'),
          t('strata-entry-reserve-hint'),
          'MiB',
        )}
        {numberRow(
          'conversation-cache-mib',
          t('strata-entry-conv-mib'),
          t('strata-entry-conv-mib-hint'),
          'MiB',
        )}
        {numberRow(
          'conversation-cache-slots',
          t('strata-entry-conv-slots'),
          t('strata-entry-conv-slots-hint'),
        )}
        {selectRow(
          'mmap-experts',
          t('strata-entry-mmap'),
          t('strata-entry-mmap-hint'),
          [
            { value: '', text: t('option-default') },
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
      <Card
        title={t('strata-entry-adaptive')}
        open={cards.isOpen('strata-entry-adaptive')}
        onToggle={() => cards.toggle('strata-entry-adaptive')}
        bodyId={`${fid}-adaptive`}
      >
        {numberRow(
          'adapt-every',
          t('strata-entry-adapt-every'),
          t('strata-entry-adapt-every-hint'),
        )}
        {numberRow(
          'adapt-swaps',
          t('strata-entry-adapt-swaps'),
          t('strata-entry-adapt-swaps-hint'),
        )}
      </Card>
    </>
  )
}
