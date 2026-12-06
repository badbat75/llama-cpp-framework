// The reason an instance's latest settings did not apply (fe/briefs/30-not-converged.md,
// sections 0 to 3): the manager's `{key, args}` of an item whose `converged` is
// false, the rows a write answers (`notConverged`), and the words they show. The
// instance a reason names is shown by its name, never by its id (N1.4, N2.10).
// The same `{key, args}` shape and the same words machinery serve the download
// warning of brief 44 (fe/briefs/44-download-warning.md): `warningText` beside
// `unfitText`, the key in the table below.
import { isRecord } from './api.ts'
import { t } from './strings.ts'

/** A reason of the list: the row key and its arguments, as the bff relays them. */
export type Reason = { key: string; args: string[] }

/** One row a write answers: the instance it is for and the reason. */
export type NotConvergedRow = { instance: string; key: string; args: string[] }

/** The reason of an item: `{key, args}` with a string key and string args,
 * else null (30 N1.2). */
export function reasonOf(value: unknown): Reason | null {
  if (!isRecord(value)) return null
  const { key, args } = value
  if (typeof key !== 'string') return null
  if (!Array.isArray(args) || !args.every((a) => typeof a === 'string'))
    return null
  return { key, args: args as string[] }
}

/** The rows of a write's reply body, its `notConverged`: each `{instance, key,
 * args}` with string fields, a malformed row is no row, and a body with no
 * list has none (30 N2.1). */
export function rowsOf(body: unknown): NotConvergedRow[] {
  if (!isRecord(body) || !Array.isArray(body.notConverged)) return []
  return body.notConverged.flatMap((row) => {
    if (!isRecord(row) || typeof row.instance !== 'string') return []
    const reason = reasonOf(row)
    return reason === null ? [] : [{ instance: row.instance, ...reason }]
  })
}

/** The keys the manager gives: the argument that names the instance (its
 * index), how many arguments the key carries, and the text the key's `api-`
 * string fills. */
const NAMED: Record<
  string,
  { instance: number; arity: number; words: (args: string[]) => string }
> = {
  'model-profile-over-memory': {
    instance: 1,
    arity: 4,
    words: (a) => t('api-model-profile-over-memory', ...a),
  },
  'model-profile-device-outside': {
    instance: 1,
    arity: 4,
    words: (a) => t('api-model-profile-device-outside', ...a),
  },
  'load-on-startup-over-max': {
    instance: 2,
    arity: 3,
    words: (a) => t('api-load-on-startup-over-max', ...a),
  },
  'load-on-startup-unlimited': {
    instance: 1,
    arity: 2,
    words: (a) => t('api-load-on-startup-unlimited', ...a),
  },
  // Brief 44 (DW5): the manager's models-folder probe: the model profile, the
  // instance, the folder and the account.
  'models-dir-not-writable': {
    instance: 1,
    arity: 4,
    words: (a) => t('api-models-dir-not-writable', ...a),
  },
}

/** The words of a reason, the instance it names shown by `nameOf`. A key the
 * fe does not know, or one with too few arguments, is `unfit-other` with the
 * key. */
export function reasonWords(
  reason: Reason,
  nameOf: (id: string) => string,
): string {
  const row = Object.hasOwn(NAMED, reason.key) ? NAMED[reason.key]! : undefined
  if (row === undefined || reason.args.length < row.arity)
    return t('unfit-other', reason.key)
  const args = reason.args.map((a, i) => (i === row.instance ? nameOf(a) : a))
  return row.words(args)
}

/** The sentence an unfit instance shows (30 N1.4): with no reason, the bare
 * sentence. */
export function unfitText(
  reason: Reason | null,
  nameOf: (id: string) => string,
): string {
  if (reason === null) return t('unfit-instance', '').trim()
  return t('unfit-instance', reasonWords(reason, nameOf)).trim()
}

/** The sentence an instance with a download warning shows (44 44.4): the
 * warning's words fill `{0}`, the instance it names shown by `nameOf`, as in
 * `unfitText`. */
export function warningText(
  warning: Reason,
  nameOf: (id: string) => string,
): string {
  return t('download-warning-instance', reasonWords(warning, nameOf))
}
