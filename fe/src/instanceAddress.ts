// The address a visitor reaches an instance at (fe/briefs/24-ux-audit.md, 23
// A4.1 to A4.3), from its record's host and port. A host that names no one
// machine (`0.0.0.0`, `::`) or only the server itself (`127.0.0.1`, `::1`,
// `localhost`, and a record with no host) is shown as the host name the page
// was loaded from, so the link works from where the visitor is; a loopback
// host seen from another host is reachable from the server machine alone, and
// the line says so in place of a link (A4.2). An IPv6 host is written in
// brackets, as a URL needs.

const LOOPBACK = ['127.0.0.1', '::1', 'localhost']
const WILDCARD = ['0.0.0.0', '::']

/** A host without the brackets of an IPv6 literal, lowercase. */
function bare(host: string): string {
  return host.replace(/^\[|\]$/g, '').toLowerCase()
}

/** A host name or an IPv4 address: letters, digits, `.`, `-` and `_`. */
const NAME = /^[A-Za-z0-9_][A-Za-z0-9_.-]*$/

/** An IPv6 literal, in brackets or not, with an optional zone id. */
const IPV6 = /^\[?([0-9A-Fa-f:.]+)(%[A-Za-z0-9._~-]+)?\]?$/

/** A name with no empty label (a single trailing dot, a rooted name, is fine),
 * and, when it has four all-digit labels, an IPv4 address: each at most 255. */
function validName(host: string): boolean {
  const labels = (host.endsWith('.') ? host.slice(0, -1) : host).split('.')
  if (labels.some((label) => label === '')) return false
  if (labels.length === 4 && labels.every((label) => /^[0-9]+$/.test(label)))
    return labels.every((label) => Number(label) <= 255)
  return true
}

/** The host as a URL writes it, or `null` when it is no host (a path, a
 * userinfo, a query, a space): an IPv6 literal in brackets, its zone id written
 * `%25` as RFC 6874 has it. */
function urlHost(host: string): string | null {
  if (NAME.test(host)) return validName(host) ? host : null
  const v6 = IPV6.exec(host)
  if (v6 === null || (v6[1]!.match(/:/g) ?? []).length < 2) return null
  return `[${v6[1]}${v6[2] === undefined ? '' : `%25${v6[2].slice(1)}`}]`
}

export type InstanceAddressLink = { url: string } | { local: true }

/** The link for a record, `null` when it has no port to reach. */
export function addressOf(
  hostname: string | null,
  port: number,
): InstanceAddressLink | null {
  if (port <= 0) return null
  const pageHost = window.location.hostname
  const given = (hostname ?? '').trim()
  if (given.startsWith('[') !== given.endsWith(']')) return null
  const record = bare(given)
  const loopback = record === '' || LOOPBACK.includes(record)
  if (loopback && !LOOPBACK.includes(bare(pageHost))) return { local: true }
  const host = urlHost(loopback || WILDCARD.includes(record) ? pageHost : given)
  return host === null ? null : { url: `http://${host}:${port}/` }
}
