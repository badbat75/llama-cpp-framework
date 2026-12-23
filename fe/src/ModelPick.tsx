// The Model profile field of a configuration's page (brief 128): the select, the
// lines that say what the picked model keeps and removes, and the list it
// offers. InstanceProfileModelEntry.tsx owns the pick and its reads.
import { useId } from 'react'
import { call, isRecord } from './api.ts'
import { engineEntries } from './engines.ts'
import { FieldError } from './Field.tsx'
import { Icon } from './Icon.tsx'
import { ReadAgain } from './ReadAgain.tsx'
import { t } from './strings.ts'

/** A model profile of the node's list: its name and the engines it has settings
 * for. */
export type PoolModel = { id: string; name: string; engines: string[] }

/** The node's model profiles, `null` when the read answers none. */
export async function readModelList(): Promise<PoolModel[] | null> {
  try {
    const reply = await call('/api/profiles/model')
    if (!reply.ok || !Array.isArray(reply.body)) return null
    return reply.body.flatMap((row) =>
      isRecord(row) && typeof row.id === 'string'
        ? [
            {
              id: row.id,
              name: typeof row.name === 'string' ? row.name : '',
              engines: (engineEntries(row) ?? []).map((e) => e.id),
            },
          ]
        : [],
    )
  } catch {
    return null
  }
}

/** What the select offers (CM128.2): the engine's named profiles and the saved
 * one, by name. */
export function modelOptions(
  list: PoolModel[] | null,
  engine: string,
  saved: { id: string; name: string },
): { id: string; name: string }[] {
  const others = (list ?? []).filter(
    (m) =>
      m.id !== saved.id &&
      m.id !== '*' &&
      m.name !== '' &&
      m.engines.includes(engine),
  )
  return [saved, ...others].sort((a, b) =>
    a.name.localeCompare(b.name, 'en', { sensitivity: 'base', numeric: true }),
  )
}

export default function ModelPick({
  selectId,
  options,
  value,
  hint,
  lines,
  loss,
  error,
  reading,
  heard,
  unfit,
  disabled,
  saving,
  listFailed,
  onPick,
  onReadList,
}: {
  selectId: string
  options: { id: string; name: string }[]
  value: string
  hint: string
  /** What the pick keeps (CM128.5, CM128.7). */
  lines: string[]
  /** What the pick removes (CM128.6), shown as a Notice (UL131.2). */
  loss: string | undefined
  error: string | undefined
  /** The status while the picked model is read, else ''. */
  reading: string
  /** What the landed pick says once to a screen reader (CM128.9). */
  heard: string
  /** Why the saved model does not apply, one line per instance (CM128.12). */
  unfit: string[]
  disabled: boolean
  saving: boolean
  listFailed: boolean
  onPick: (id: string) => void
  onReadList: () => Promise<void>
}) {
  const uid = useId()
  const errorId = `${uid}-error`
  const texts = [hint, ...lines]
  const lossId = `${uid}-loss`
  const describedBy = [
    ...texts.map((_, i) => `${uid}-${i}`),
    ...(loss === undefined ? [] : [lossId]),
    ...(error === undefined ? [] : [errorId]),
  ].join(' ')
  return (
    <div className="field">
      <div className="field-label">
        <label htmlFor={selectId}>
          {t('instance-profile-models-add-label')}
        </label>
      </div>
      <div className="field-control">
        <select
          id={selectId}
          value={value}
          disabled={disabled}
          aria-disabled={saving || undefined}
          aria-invalid={error === undefined ? undefined : true}
          aria-describedby={describedBy}
          onChange={(e) => {
            if (!saving) onPick(e.currentTarget.value)
          }}
        >
          {options.map((o) => (
            <option key={o.id} value={o.id}>
              {o.name}
            </option>
          ))}
        </select>
        {listFailed && (
          <>
            <p className="field-hint">
              {t('instance-profile-models-load-failed')}
            </p>
            <ReadAgain onRead={onReadList} />
          </>
        )}
        {texts.map((text, i) => (
          <p key={i} id={`${uid}-${i}`} className="field-hint">
            {text}
          </p>
        ))}
        {loss !== undefined && (
          <p id={lossId} className="notice field-hint">
            <Icon name="triangle-alert" />
            <span>{loss}</span>
          </p>
        )}
        <span role="status" className="visually-hidden">
          {heard}
        </span>
        {error !== undefined && <FieldError id={errorId} text={error} />}
        {unfit.map((text, i) => (
          <p key={i} className="notice field-hint">
            <Icon name="triangle-alert" />
            <span>{text}</span>
          </p>
        ))}
      </div>
      <p role="status">{reading}</p>
    </div>
  )
}
