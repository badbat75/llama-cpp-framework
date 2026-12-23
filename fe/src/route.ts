// The page's hash routes (fe/DESIGN.md, section 2.3): the bff serves only /
// and /assets/*, so the fe routes on the fragment.

/** What a metric window shows (brief 130, NC130.1): `pci` for a card's. */
export type Metric =
  { kind: 'cpu' | 'ram'; pci: null } | { kind: 'gpu' | 'vram'; pci: string }

/** The metric `#/metrics/<rest>` names, null when it names none. */
function metricOf(rest: string): Metric | null {
  if (rest === 'cpu' || rest === 'ram') return { kind: rest, pci: null }
  const card =
    /^(gpu|vram)\/([0-9a-f]{4}:[0-9a-f]{2}:[0-9a-f]{2}\.[0-7])$/.exec(
      rest.replace(/%3A/gi, ':'),
    )
  return card && { kind: card[1] as 'gpu' | 'vram', pci: card[2]! }
}

export type Route =
  | { page: 'overview' }
  | { page: 'sign-in' }
  | { page: 'about' }
  | { page: 'node' }
  | { page: 'settings-network' }
  | { page: 'settings-system' }
  | { page: 'settings-gateway' }
  | { page: 'traffic' }
  /** The speeds' history (brief 136): `config` null for an address that
   *  names none, absent for the list. */
  | { page: 'speeds'; config?: string | null }
  | { page: 'logs'; log: string }
  | { page: 'metric'; metric: Metric | null }
  | { page: 'model-profiles' }
  | { page: 'model-profile'; id: string }
  | { page: 'server-profiles' }
  | { page: 'server-profile'; id: string }
  | { page: 'instance-profiles' }
  | { page: 'instance-profile'; id: string }
  | { page: 'instance-profile-model'; id: string; model: string }
  | { page: 'instance'; id: string }
  | { page: 'not-found' }

export function parseRoute(hash: string): Route {
  if (hash === '' || hash === '#' || hash === '#/') return { page: 'overview' }
  if (hash === '#/sign-in') return { page: 'sign-in' }
  if (hash === '#/about') return { page: 'about' }
  if (hash === '#/node') return { page: 'node' }
  if (hash === '#/settings/network') return { page: 'settings-network' }
  if (hash === '#/settings/system') return { page: 'settings-system' }
  if (hash === '#/settings/gateway') return { page: 'settings-gateway' }
  // The gateway's live traffic window (brief 134).
  if (hash === '#/traffic') return { page: 'traffic' }
  // The speeds' history windows (brief 136 LT136.13).
  if (hash === '#/speeds') return { page: 'speeds' }
  const speeds = /^#\/speeds\/(.*)$/.exec(hash)
  if (speeds) {
    const config = /^[0-9a-f]{8}$/.test(speeds[1]!) ? speeds[1]! : null
    return { page: 'speeds', config }
  }
  // The log's window (brief 71, LG.1; brief 129): `log` is the route's rest.
  // The bare `#/logs` is rewritten to the Overview before it is read here.
  const logs = /^#\/logs\/(.*)$/.exec(hash)
  if (logs) return { page: 'logs', log: logs[1]! }
  const metric = /^#\/metrics\/(.*)$/.exec(hash)
  if (metric) return { page: 'metric', metric: metricOf(metric[1]!) }
  if (hash === '#/profiles/model') return { page: 'model-profiles' }
  if (hash === '#/profiles/server') return { page: 'server-profiles' }
  if (hash === '#/profiles/instance') return { page: 'instance-profiles' }
  const instanceProfileModel =
    /^#\/profiles\/instance\/([^/]+)\/models\/([^/]+)$/.exec(hash)
  if (instanceProfileModel) {
    try {
      return {
        page: 'instance-profile-model',
        id: decodeURIComponent(instanceProfileModel[1]!),
        model: decodeURIComponent(instanceProfileModel[2]!),
      }
    } catch {
      // A bad escape (`%zz`) is no entry: the not-found page, and nothing read.
      return { page: 'not-found' }
    }
  }
  const instanceProfile = /^#\/profiles\/instance\/([^/]+)$/.exec(hash)
  if (instanceProfile) {
    try {
      return {
        page: 'instance-profile',
        id: decodeURIComponent(instanceProfile[1]!),
      }
    } catch {
      // A bad escape (`%zz`) is no profile: the not-found page, and nothing read.
      return { page: 'not-found' }
    }
  }
  const serverProfile = /^#\/profiles\/server\/([^/]+)$/.exec(hash)
  if (serverProfile) {
    try {
      return {
        page: 'server-profile',
        id: decodeURIComponent(serverProfile[1]!),
      }
    } catch {
      // A bad escape (`%zz`) is no profile: the not-found page, and nothing read.
      return { page: 'not-found' }
    }
  }
  const modelProfile = /^#\/profiles\/model\/([^/]+)$/.exec(hash)
  if (modelProfile) {
    try {
      return { page: 'model-profile', id: decodeURIComponent(modelProfile[1]!) }
    } catch {
      return { page: 'not-found' }
    }
  }
  const instance = /^#\/instances\/([^/]+)$/.exec(hash)
  if (instance) {
    try {
      return { page: 'instance', id: decodeURIComponent(instance[1]!) }
    } catch {
      return { page: 'not-found' }
    }
  }
  return { page: 'not-found' }
}

/**
 * The address an old `#/models` bookmark stands for, so the app rewrites it
 * (fe/briefs/05b-profiles-nav.md, 5b.8 and 5b.9): `#/models` becomes
 * `#/profiles/model` and `#/models/<rest>` becomes `#/profiles/model/<rest>`,
 * with `<rest>` copied byte for byte, never decoded and re-encoded. The result
 * is then read by the rules above, so `#/models/` lands on the not-found page
 * the new address has. null for every other address: `#/modelsx` is not one.
 */
export function legacyHref(hash: string): string | null {
  if (hash === '#/models') return '#/profiles/model'
  // The bare log address has no page (129 LW129.10): the Overview.
  if (hash === '#/logs') return '#/'
  // The bare metric address has none either (130 NC130.1): the node's page.
  if (hash === '#/metrics') return '#/node'
  const rest = /^#\/models\/(.*)$/.exec(hash)
  return rest === null ? null : `#/profiles/model/${rest[1]}`
}

/** The link to an instance's page. */
export function instanceHref(id: string): string {
  return `#/instances/${encodeURIComponent(id)}`
}

/** The link to a log's screen (brief 71, LG.1): `log` is the route's rest,
 *  e.g. `manager`, `web`, `gateway` or `instance/<id>`. */
export function logHref(log: string): string {
  return `#/logs/${log}`
}

/** The link to an instance profile's page (brief 22, IP5.2; the page is
 * brief 26's). */
export function instanceProfileHref(id: string): string {
  return `#/profiles/instance/${encodeURIComponent(id)}`
}

/** The link to one model's placement entry of an instance profile (brief 22,
 * IP5.5). */
export function instanceProfileModelHref(id: string, model: string): string {
  return `${instanceProfileHref(id)}/models/${encodeURIComponent(model)}`
}

/** The link to a model profile's page. */
export function modelProfileHref(id: string): string {
  return `#/profiles/model/${encodeURIComponent(id)}`
}

/** The link to a server profile's page (fe/briefs/16-server-profiles-and-instances.md, 17a.1). */
export function serverProfileHref(id: string): string {
  return `#/profiles/server/${encodeURIComponent(id)}`
}

/**
 * True of an id no read can name: the URL parser drops a `.` path segment and
 * resolves `..` against the parent, so `/api/profiles/model/<id>` would reach another
 * route (fe/briefs/02-models.md, 59a). The bff refuses both ids, so "there is
 * no such model profile" is true of every model profile the web can serve.
 */
export function modelProfileIdUnreadable(id: string): boolean {
  return id === '.' || id === '..'
}
