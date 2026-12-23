// The Strata configuration's GPUs and Layer split rows (fe/briefs/
// 109-strata-gpu-split.md): the GPUs are a checkbox row per card of the server
// profile's backend (Strata's card N is the device `ROCm<N>` on HIP and
// `CUDA<N>` on CUDA, ARCHITECTURE.md "(11) Brief 109 decisions", decision 2),
// the Layer split one slider per boundary between the checked cards, bounded by
// the model's layers. The pure helpers say what each row reads and writes; the
// state is the page's draft (`gpu`) and its boxes (`layer-split`).
import { useState } from 'react'
import type { Boxed } from './boxed.ts'
import {
  Check,
  FieldError,
  GroupField,
  Hint,
  HintToggle,
  UnsetNote,
  useFieldsOff,
} from './Field.tsx'
import {
  MoveButton,
  memoryOf,
  type GpuDevice,
  type GpuProbe,
} from './GpuSplit.tsx'
import { fieldId } from './ModelProfileCards.tsx'
import { TextRow } from './StrataModelForm.tsx'
import type { ModelFacts } from './api.ts'
import { t } from './strings.ts'

/** The cards a `gpu` value names, in its order: `[]` for none, `null` for text
 * that is not a comma list of whole numbers (SG109.4). */
export function cardList(text: string | undefined): number[] | null {
  const trimmed = (text ?? '').trim()
  if (trimmed === '') return []
  const parts = trimmed.split(',').map((part) => part.trim())
  if (!parts.every((part) => /^\d+$/.test(part))) return null
  const cards = parts.map(Number)
  return new Set(cards).size === cards.length ? cards : null
}

/** The trunk layers of the model, `blockCount - mtpHeads` (SG109.7); null when
 * there are no facts or too few layers to cut. */
export function layerCount(facts: ModelFacts | null): number | null {
  if (facts === null) return null
  const layers = facts.blockCount - facts.mtpHeads
  return layers >= 3 ? layers : null
}

/** The first layer of each later card at an even split, `round(L x (i + 1) / n)`
 * (SG109.8), kept rising inside the bounds. */
export function evenSplit(layers: number, cards: number): number[] {
  const out: number[] = []
  for (let i = 0; i < cards - 1; i++) {
    const wanted = Math.round((layers * (i + 1)) / cards)
    out.push(Math.max(wanted, i === 0 ? 2 : out[i - 1]! + 1))
  }
  return out
}

/** The lowest and highest first layer of boundary `i` of `cards`, after the one
 * before it (SG109.7). */
function bounds(
  i: number,
  before: number | undefined,
  layers: number,
  cards: number,
): [number, number] {
  return [before === undefined ? 2 : before + 1, layers - (cards - 1 - i)]
}

/** The boundaries a `layer-split` text holds for `cards` cards: `null` when it
 * cannot hold them (wrong count, not whole numbers, not rising, below 2, past
 * the last layer when `layers` is known) (SG109.10). */
export function splitOf(
  text: string,
  cards: number,
  layers: number | null,
): number[] | null {
  const parts = text.split(',').map((part) => part.trim())
  if (parts.length !== cards - 1 || !parts.every((p) => /^\d+$/.test(p)))
    return null
  const values = parts.map(Number)
  for (let i = 0; i < values.length; i++) {
    const before = i === 0 ? undefined : values[i - 1]
    const low = before === undefined ? 2 : before + 1
    const high = layers === null ? Infinity : layers - (cards - 1 - i)
    if (values[i]! < low || values[i]! > high) return null
  }
  return values
}

/** Whether the page's Save refuses the layer split (SG109.9): no layer count,
 * a text typed, and not a rising list of `cards - 1` numbers from 2. */
export function splitRefused(
  gpu: string | undefined,
  split: Boxed | undefined,
  facts: ModelFacts | null,
): boolean {
  const cards = cardList(gpu)
  if (cards === null || cards.length < 2 || layerCount(facts) !== null)
    return false
  if (split === undefined || split.ticked || split.text.trim() === '')
    return false
  return splitOf(split.text, cards.length, null) === null
}

/** One card row (SG109.1). `key` is the React key, `n` the card number. */
type Row = {
  key: string
  n: number
  text: string
  name: string | null
  memory: string | null
  detected: boolean
}

/** The rows: the checked cards in the file's order, then the others in probe
 * order. The backend (hip, cuda) picks the probe's rows by their id; an unknown
 * backend takes every row, labelled by its id alone. On CUDA two cards of
 * different names draw no name and no memory (decision 2). */
function rowsOf(
  probe: GpuProbe,
  backend: string,
  checked: number[],
): Row[] | null {
  const prefix = backend === 'hip' ? 'ROCm' : backend === 'cuda' ? 'CUDA' : ''
  const cards: { device: GpuDevice; n: number }[] = []
  for (const device of probe.devices) {
    const found = /(\d+)$/.exec(device.id)
    if (found === null || !device.id.startsWith(prefix)) continue
    cards.push({ device, n: Number(found[1]) })
  }
  // Two rows with one card number cannot be told apart in `gpu`: no rows.
  if (cards.length === 0 || new Set(cards.map((c) => c.n)).size < cards.length)
    return null
  const anonymous =
    backend === 'cuda' &&
    new Set(cards.map((card) => card.device.name)).size > 1
  const detected = (n: number): Row => {
    const card = cards.find((one) => one.n === n)
    if (card === undefined)
      return {
        key: `card-${n}`,
        n,
        text: t('strata-entry-card', `${n}`),
        name: probe.probeAnswered ? t('model-profile-gpu-not-detected') : null,
        memory: null,
        detected: false,
      }
    return rowOfCard(card, backend, anonymous)
  }
  const first = checked.map(detected)
  const rest = cards
    .filter((card) => !checked.includes(card.n))
    .map((card) => rowOfCard(card, backend, anonymous))
  return [...first, ...rest]
}

function rowOfCard(
  card: { device: GpuDevice; n: number },
  backend: string,
  anonymous: boolean,
): Row {
  return {
    key: card.device.id,
    n: card.n,
    text:
      backend === 'hip' || backend === 'cuda'
        ? t('strata-entry-card', `${card.n}`)
        : card.device.id,
    name: anonymous ? null : card.device.name,
    memory: anonymous ? null : memoryOf(card.device),
    detected: true,
  }
}

/** The GPUs fieldset (SG109.1 to SG109.5): the checkbox rows, Move up and Move
 * down with two or more checked, the default line with none. */
export function StrataGpus({
  probe,
  backend,
  value,
  error,
  changed,
  onChange,
  oneCard = false,
}: {
  /** The shape's program runs the model on one card (brief 126): no layer
   * roles, a line saying so with two or more checked. */
  oneCard?: boolean
  /** The node's probe, `null` when the read failed. */
  probe: GpuProbe | null
  backend: string
  value: string
  error: string | undefined
  changed: boolean
  /** The new `gpu` text: the checked card numbers in row order. */
  onChange: (text: string) => void
}) {
  const id = fieldId('gpu')
  const off = useFieldsOff(undefined)
  const [open, setOpen] = useState(false)
  const list = cardList(value)
  const checked = list ?? []
  const hint = oneCard
    ? t('strata-entry-gpu-hint-nemochonk')
    : t('strata-entry-gpu-hint')
  const oneLine = oneCard && checked.length >= 2
  // A failed probe leaves the file's cards, as rows with no name and no memory
  // (SG109.5): they can be unchecked and moved, no other card added.
  const rows =
    probe === null
      ? checked.map((n): Row => ({
          key: `card-${n}`,
          n,
          text: t('strata-entry-card', `${n}`),
          name: null,
          memory: null,
          detected: false,
        }))
      : rowsOf(probe, backend, checked)
  if (rows === null)
    return (
      <TextRow
        id={id}
        label={t('strata-entry-gpu')}
        hint={hint}
        error={error}
        changed={changed}
        value={value}
        placeholder=""
        onChange={onChange}
      />
    )
  const compose = (cards: number[]) => onChange(cards.join(','))
  const toggle = (n: number) =>
    compose(
      checked.includes(n) ? checked.filter((c) => c !== n) : [...checked, n],
    )
  const move = (n: number, dir: 'up' | 'down') => {
    const at = checked.indexOf(n)
    const to = dir === 'up' ? at - 1 : at + 1
    if (at < 0 || to < 0 || to >= checked.length) return
    const next = [...checked]
    next[at] = next[to]!
    next[to] = n
    compose(next)
  }
  return (
    <fieldset
      className={changed ? 'field changed' : 'field'}
      aria-labelledby={`${id}-label`}
      aria-describedby={oneLine ? `${id}-one` : undefined}
    >
      <legend>
        <span className="field-label">
          <span id={`${id}-label`}>{t('strata-entry-gpu')}</span>
          <HintToggle
            label={t('strata-entry-gpu')}
            open={open}
            hintId={`${id}-hint`}
            onToggle={() => setOpen((o) => !o)}
          />
        </span>
      </legend>
      {list === null ? (
        <p>{t('strata-entry-gpu-unreadable', value)}</p>
      ) : checked.length === 0 && probe !== null ? (
        <p>{t('strata-entry-gpu-default')}</p>
      ) : null}
      <Hint id={`${id}-hint`} text={hint} open={open} />
      {probe === null && <p>{t('model-profile-gpu-failed')}</p>}
      {rows.length > 0 && (
        <ul role="list" className="check-list gpu-rows">
          {rows.map((row, i) => {
            const at = checked.indexOf(row.n)
            const on = at >= 0
            const role =
              oneCard || probe === null || checked.length < 2 || !on
                ? null
                : at === 0
                  ? t('strata-entry-card-first')
                  : at === checked.length - 1
                    ? t('strata-entry-card-last')
                    : null
            const note = [row.memory, role].filter((one) => one !== null)
            const box = i === 0 ? `${id}-control` : `${id}-box-${row.key}`
            const memoryId = `model-profile-gpu-memory-${row.key}`
            return (
              <li key={row.key}>
                <label className="check" htmlFor={box}>
                  <input
                    type="checkbox"
                    id={box}
                    checked={on}
                    disabled={off}
                    aria-invalid={
                      i === 0 && error !== undefined ? 'true' : undefined
                    }
                    aria-describedby={
                      [
                        note.length > 0 ? memoryId : '',
                        i === 0 && error !== undefined ? `${id}-error` : '',
                      ]
                        .filter((one) => one !== '')
                        .join(' ') || undefined
                    }
                    onChange={() => toggle(row.n)}
                  />
                  <span className="gpu-label">
                    <span className="gpu-id">{row.text}</span>
                    {row.name === null ? '' : ` ${row.name}`}
                  </span>
                </label>
                {note.length > 0 && (
                  <p className="muted" id={memoryId}>
                    {note.join(' · ')}
                  </p>
                )}
                {on && checked.length >= 2 && (
                  <span className="check-list-actions">
                    <MoveButton
                      id={row.text}
                      dir="up"
                      label={t('model-profile-gpu-move-up')}
                      at={at}
                      onMove={() => move(row.n, 'up')}
                    />
                    <MoveButton
                      id={row.text}
                      dir="down"
                      label={t('model-profile-gpu-move-down')}
                      at={at}
                      last={checked.length - 1}
                      onMove={() => move(row.n, 'down')}
                    />
                  </span>
                )}
              </li>
            )
          })}
        </ul>
      )}
      {oneLine && (
        <UnsetNote
          id={`${id}-one`}
          text={t('strata-entry-gpu-one-nemochonk')}
        />
      )}
      {error !== undefined && <FieldError id={`${id}-error`} text={error} />}
      {changed && (
        <span id={`${id}-changed`} className="visually-hidden">
          {t('field-changed')}
        </span>
      )}
    </fieldset>
  )
}

/** The Layer split group (SG109.6 to SG109.10), drawn by the caller only with
 * two or more cards checked: the Default box, then one slider per boundary
 * (a number field per boundary with no layer count). */
export function StrataLayerSplit({
  cards,
  facts,
  box,
  error,
  changed,
  notice,
  onTick,
  onText,
}: {
  /** The shape's refusal of a held split (brief 126). */
  notice?: { id: string; text: string }
  /** The checked cards in row order: boundary i starts card `cards[i + 1]`. */
  cards: number[]
  facts: ModelFacts | null
  box: Boxed
  error: string | undefined
  changed: boolean
  onTick: (ticked: boolean) => void
  onText: (text: string) => void
}) {
  const id = fieldId('layer-split')
  const off = useFieldsOff(undefined)
  const layers = layerCount(facts)
  const n = cards.length
  const held = splitOf(box.text, n, layers)
  const even = layers === null ? null : evenSplit(layers, n)
  const shown = layers === null ? null : box.ticked ? even : (held ?? even)
  const unreadable = !box.ticked && box.text.trim() !== '' && held === null

  const tick = (ticked: boolean) => {
    if (ticked) return onTick(true)
    // Unticked, the thumbs are where they were held, else at the even split.
    onText(held !== null ? box.text : even === null ? '' : even.join(','))
  }
  const slide = (i: number, raw: string) => {
    const next = [...shown!]
    next[i] = Number(raw)
    for (let j = i + 1; j < next.length; j++)
      next[j] = Math.max(next[j]!, next[j - 1]! + 1)
    onText(next.join(','))
  }
  const typed = (i: number, raw: string) => {
    const parts = box.text.split(',')
    while (parts.length < n - 1) parts.push('')
    parts[i] = raw
    onText(parts.slice(0, n - 1).join(','))
  }
  const lines =
    shown === null || box.ticked
      ? null
      : cards.map((card, j) => {
          const start = j === 0 ? 0 : shown[j - 1]!
          const end = j === n - 1 ? layers! - 1 : shown[j]! - 1
          return t(
            'strata-entry-split-line',
            `${card}`,
            `${start}`,
            `${end}`,
            `${end - start + 1}`,
          )
        })
  // The fields a refusal marks with no layer count: the numbers that are not
  // rising from 2, else the first.
  const parts = box.text.split(',').map((part) => part.trim())
  const bad = parts.map(
    (part, i) =>
      !/^\d+$/.test(part) ||
      Number(part) < 2 ||
      (i > 0 && Number(part) <= Number(parts[i - 1])),
  )
  const invalid = (i: number) =>
    error !== undefined && (bad.some((one) => one) ? (bad[i] ?? true) : i === 0)

  return (
    <GroupField
      id={id}
      label={t('strata-entry-layer-split')}
      hint={t('strata-entry-layer-split-hint')}
      error={error}
      changed={changed}
      after={
        <>
          {notice !== undefined && (
            <UnsetNote id={notice.id} text={notice.text} />
          )}
          {layers === null && (
            <p className="muted">{t('strata-entry-split-no-count')}</p>
          )}
          {unreadable && (
            <p className="muted">
              {t('strata-entry-split-unreadable', box.text)}
            </p>
          )}
          {lines !== null && (
            <ul role="list" className="plain muted">
              {lines.map((line, j) => (
                <li key={cards[j]}>{line}</li>
              ))}
            </ul>
          )}
        </>
      }
    >
      <Check
        id={`${id}-box`}
        text={t('option-default')}
        checked={box.ticked}
        onChange={tick}
      />
      {cards.slice(1).map((card, i) => {
        const name = t('strata-entry-split-first', `${card}`)
        const control = i === 0 ? `${id}-control` : `${id}-control-${i}`
        if (shown === null) {
          const text = box.ticked ? '' : (parts[i] ?? '')
          return (
            <div key={card} className="range-block">
              <label htmlFor={control}>{name}</label>
              <input
                type="text"
                id={control}
                className="number"
                inputMode="numeric"
                value={text}
                disabled={off || box.ticked}
                aria-invalid={invalid(i) ? 'true' : undefined}
                aria-describedby={notice?.id}
                onChange={(e) => typed(i, e.target.value)}
              />
            </div>
          )
        }
        const [low, high] = bounds(i, shown[i - 1], layers!, n)
        const value = shown[i]!
        return (
          <div key={card} className="range-block">
            <span>
              <label htmlFor={control}>{name}</label>{' '}
              <span className="range-value">
                {box.ticked ? t('strata-entry-split-auto') : `${value}`}
              </span>
            </span>
            <span className="range-track">
              <span className="muted" aria-hidden="true">
                {low}
              </span>
              <input
                type="range"
                id={control}
                min={low}
                max={high}
                step={1}
                value={value}
                disabled={off || box.ticked}
                aria-invalid={invalid(i) ? 'true' : undefined}
                aria-valuetext={
                  box.ticked
                    ? t('strata-entry-split-auto')
                    : t(
                        'strata-entry-split-valuetext',
                        `${value}`,
                        `${cards[i]}`,
                        `${i === 0 ? 0 : shown[i - 1]}`,
                        `${value - 1}`,
                        `${card}`,
                      )
                }
                onChange={(e) => slide(i, e.target.value)}
              />
              <span className="muted" aria-hidden="true">
                {high}
              </span>
            </span>
          </div>
        )
      })}
    </GroupField>
  )
}
