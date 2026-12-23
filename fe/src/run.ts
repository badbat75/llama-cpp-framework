// The run verbs of an instance, shared by the instance page and the Overview's
// tile (fe/briefs/24-ux-audit.md, 23 A1.1): the same three actions, the same
// words, icons and state rules, and the same text for a failed one. The page
// owns its polls; the tile follows its own run with the same action poll since
// brief 67 SF.8 (a Start answers at once, so one fresh read always found it
// starting), on the same waits and the same deadlines below.
import { apiError, call, sessionRevoked } from './api.ts'
import { type IconName } from './Icon.tsx'
import { t } from './strings.ts'

/** One of the three verbs, in the order every page shows them. */
export type Action = 'start' | 'stop' | 'restart'

export const ACTIONS: Action[] = ['start', 'stop', 'restart']

/** The action poll's wait after an answer, and the limit of each action: a
 * Start, and a Stop or Restart under the service, which can save slot
 * snapshots for minutes before it stops (41b, 41c, 4d S2.1). */
export const ACTION_MS = 1000
const ACTION_LIMIT_MS = 60_000
const ACTION_LIMIT_STOP_MS = 360_000

/** When an action's poll ends, counted from its 2xx answer (now). */
export function actionDeadline(action: Action): number {
  const limit = action === 'start' ? ACTION_LIMIT_MS : ACTION_LIMIT_STOP_MS
  return Date.now() + limit
}

/** The counters of the instance page's head run buttons (56 RO.14,
 * fe/briefs/56-restart-offer-clears.md): `started` at each click of Start,
 * Stop or Restart, `sent` at each 2xx answer. The page's two sections watch
 * them to end their restart lines: a line ends on a run clicked after the
 * line and answered 2xx, which moves both counters past the values the line
 * was set with. */
export type RunCounts = { started: number; sent: number }

/** The verb's word. */
export function runLabel(action: Action): string {
  switch (action) {
    case 'start':
      return t('run-start')
    case 'stop':
      return t('run-stop')
    case 'restart':
      return t('run-restart')
  }
}

/** The verb's icon (08-hearth-h8-icons.md H8b.1), beside the word it says. */
export function runIcon(action: Action): IconName {
  switch (action) {
    case 'start':
      return 'play'
    case 'stop':
      return 'square'
    case 'restart':
      return 'rotate-cw'
  }
}

/** The line the page shows while `action` runs. */
export function runningText(action: Action): string {
  switch (action) {
    case 'start':
      return t('run-starting')
    case 'stop':
      return t('run-stopping')
    case 'restart':
      return t('run-restarting')
  }
}

/** The outcome of `action` once a read gives `state`, null while it runs (42a). */
export function settledText(action: Action, state: string): string | null {
  if (state === 'failed') return t('run-ended-failed')
  if (action === 'start' && state === 'active') return t('run-started')
  if (action === 'restart' && state === 'active') return t('run-restarted')
  if (action === 'stop' && state === 'inactive') return t('run-stopped')
  return null
}

/** The buttons a state leaves inactive (40a); an unknown state leaves none. */
export function inactiveIn(state: string, action: Action): boolean {
  switch (state) {
    case 'active':
      return action === 'start'
    case 'inactive':
    case 'failed':
      return action !== 'start'
    case 'activating':
    case 'deactivating':
      return true
    default:
      return false
  }
}

/** Sends the action: 'ok' on any 2xx, else 'signed-out' or the error key. */
export async function sendAction(id: string, action: Action): Promise<string> {
  try {
    const reply = await call(
      `/api/instances/${encodeURIComponent(id)}/${action}`,
      { method: 'POST' },
    )
    if (reply.ok) return 'ok'
    if (reply.status === 401) return 'signed-out'
    if (sessionRevoked(reply)) return 'revoked'
    return apiError(reply.body)?.key ?? 'failed'
  } catch {
    return 'failed'
  }
}

/** The run alert of a failed action, by its key (43). `name` is the name the
 * page shows for the instance, so a refusal that names it says what the eye
 * reads (24 A1.4 D1). `args` is the reply's, for a refusal that fills them. */
export function failureText(
  name: string,
  key: string,
  args: string[] = [],
): string {
  switch (key) {
    // The first arg is the other instance's name, as the manager gives it.
    case 'exclusive-group-boot':
      return t('api-exclusive-group-boot', ...args)
    case 'signed-out':
      return t('session-ended-retry')
    case 'revoked':
      return t('session-revoked')
    case 'client-not-authorized':
      return t('api-client-not-authorized')
    case 'client-no-instance':
      return t('instance-gone')
    // The 17c refusal: trying again cannot help, the instance needs a model
    // profile first.
    case 'instance-no-model-profiles':
      return t('api-instance-no-model-profiles', name)
    case 'client-unavailable':
      return t('api-client-unavailable')
    case 'client-service-failed':
      return t('api-client-service-failed')
    // A 504 reached the manager: the write may have happened, and the page
    // reads again to show what the manager holds (16 17f.10).
    case 'client-timeout':
      return t('write-timeout')
    default:
      return t('request-failed')
  }
}
