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

/** A host as a URL writes it: an IPv6 literal in brackets. */
function bracketed(host: string): string {
  return host.includes(':') && !host.startsWith('[') ? `[${host}]` : host
}

export type InstanceAddressLink = { url: string } | { local: true }

/** The link for a record, `null` when it has no port to reach. */
export function addressOf(
  hostname: string | null,
  port: number,
): InstanceAddressLink | null {
  if (port <= 0) return null
  const pageHost = window.location.hostname
  const record = bare(hostname ?? '')
  const loopback = record === '' || LOOPBACK.includes(record)
  if (loopback && !LOOPBACK.includes(bare(pageHost))) return { local: true }
  const host =
    loopback || WILDCARD.includes(record) ? pageHost : (hostname ?? '').trim()
  return { url: `http://${bracketed(host)}:${port}/` }
}
