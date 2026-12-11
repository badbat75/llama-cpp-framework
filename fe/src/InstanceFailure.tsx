// The reason a failed instance gives (fe/briefs/67-start-failure-and-devices.md,
// Part A): the flat {key, args} pair the bff's rows carry (`failure_value`,
// BLs4), the sentence the instance page and the Overview's tile show, and the
// gate that keeps the reason a row held before a click from reading as the
// new run's (67 SF.7).
import { t } from './strings.ts'

/** One failed row's reason (67 A1): the reason's own key, flat, and its
 * values. The five keys are the ones `pai_core::unit_failure` sends on the
 * wire. Beside them `run` (67 SC.1, BLs5d): the opaque id of the run the
 * reason belongs to, kept only when the row carries one as a non-empty
 * string, so the gate tells a retry's failure from the old run's. */
export type Failure = { key: string; args: string[]; run?: string }

/** The gate of 67 SF.7, one piece of state per follower of a run: the reason
 * the row held at the click on Start, Stop or Restart. The reads that still
 * answer failed with it, before any read says another state or another reason,
 * are the old state, not the new run's: they settle nothing and show no
 * reason. Null while no run is followed. */
export type RunGate = { failure: Failure } | null

/** The five keys of the protocol (67 A1). */
const KEYS = [
  'instance-failed-line',
  'instance-failed-exit-code',
  'instance-failed-signal',
  'instance-failed-timeout',
  'instance-failed-other',
]

/** The four keys that carry one value (67 A1's table);
 * `instance-failed-timeout` carries none. A row of one of the four with no
 * value names no reason (67 SF.1b). */
const KEYS_WITH_ARG = [
  'instance-failed-line',
  'instance-failed-exit-code',
  'instance-failed-signal',
  'instance-failed-other',
]

/** `failure` of a row as a {key, args} pair, null for anything else (67 SF.1):
 * missing, null, not an object, an unknown key, args that are not an array of
 * strings, or one of the four keys that carry a value with no value hold name
 * no reason. The run (67 SC.1) rides beside them when it is a non-empty
 * string, and leaves the Failure with no run member otherwise (absent, not a
 * string, empty); a run of any other type does not void the reason. */
export function failureIn(value: unknown): Failure | null {
  if (typeof value !== 'object' || value === null) return null
  const { key, args, run } = value as Record<string, unknown>
  if (typeof key !== 'string' || !KEYS.includes(key)) return null
  if (!Array.isArray(args) || !args.every((arg) => typeof arg === 'string'))
    return null
  if (KEYS_WITH_ARG.includes(key) && args.length === 0) return null
  return {
    key,
    args: args as string[],
    ...(typeof run === 'string' && run !== '' ? { run } : {}),
  }
}

/** The two reasons are the old run's one (67 SF.7), as the gate of a followed
 * run reads them (67 SC.2): when both carry a run (67 SC.1), the run alone
 * tells them apart, so a retry that fails with the same line but a new run is
 * the new run's failure and settles at once; when either carries none (an
 * older bff, a manager with no invocation), today's rule stands: the same key
 * and the same values in the same order are the old state. */
export function sameFailure(a: Failure | null, b: Failure | null): boolean {
  if (a === null || b === null) return a === b
  if (a.run !== undefined && b.run !== undefined) return a.run === b.run
  return (
    a.key === b.key &&
    a.args.length === b.args.length &&
    a.args.every((arg, i) => arg === b.args[i])
  )
}

/** A keyed reason's text (67 A1's table). The engine's line is data, not a
 * keyed text: `FailureText` draws it in span.mono. */
function keyedText(failure: Failure): string {
  switch (failure.key) {
    case 'instance-failed-exit-code':
      return t('api-instance-failed-exit-code', ...failure.args)
    case 'instance-failed-signal':
      return t('api-instance-failed-signal', ...failure.args)
    case 'instance-failed-timeout':
      return t('api-instance-failed-timeout', ...failure.args)
    case 'instance-failed-other':
      return t('api-instance-failed-other', ...failure.args)
    default:
      return ''
  }
}

/** The reason sentence, without its paragraph: `instance-failure` filled with
 * the engine's line in a span.mono when the reason is the line itself (the
 * string split on {0} as the stale-state line and the fields do), and with the
 * keyed text in the body font otherwise (67 SF.2). `plain` (BLs5e) draws the
 * engine's line in the body font too, no span.mono: the Overview tile sets it,
 * the instance page keeps the mono. */
export function FailureText({
  failure,
  plain = false,
}: {
  failure: Failure
  /** The engine's line in the body font, no span.mono. */
  plain?: boolean
}) {
  if (failure.key === 'instance-failed-line') {
    const [before, after] = t('instance-failure').split('{0}')
    const line = failure.args[0] ?? ''
    return (
      <>
        {before}
        {plain ? line : <span className="mono">{line}</span>}
        {after}
      </>
    )
  }
  return <>{t('instance-failure', keyedText(failure))}</>
}
