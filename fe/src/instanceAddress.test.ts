// `addressOf` (instanceAddress.ts, 23 A4.1 to A4.3 and 24 A4b) as a function of
// the record's host and port and the host name the page was loaded from.
import { afterEach, expect, test, vi } from 'vitest'
import { addressOf } from './instanceAddress.ts'

afterEach(() => vi.unstubAllGlobals())

function from(hostname: string) {
  vi.stubGlobal('location', { hostname })
}

function url(host: string | null, port = 8580): string | undefined {
  const found = addressOf(host, port)
  return found !== null && 'url' in found ? found.url : undefined
}

test('24 A4b: a host that is not a host gives no link: a path, a userinfo, a query, a space, nothing but punctuation', () => {
  from('gpu-box.lan')
  for (const host of [
    'evil.com/x',
    'a@b',
    '?',
    'a b',
    'a#b',
    'a:b:c:d:zz',
    '//x',
  ])
    expect(url(host), `"${host}" has no link`).toBeUndefined()
})

test('24 A4b: the hosts the brief writes keep their link: an address, a name, an IPv6 literal in brackets, a bracketed one as given', () => {
  from('gpu-box.lan')
  expect(url('10.0.0.9')).toBe('http://10.0.0.9:8580/')
  expect(url('gpu-box.lan')).toBe('http://gpu-box.lan:8580/')
  expect(url('2001:db8::1')).toBe('http://[2001:db8::1]:8580/')
  expect(url('[2001:db8::1]')).toBe('http://[2001:db8::1]:8580/')
})

test('24 A4b: spaces around a Hostname are trimmed before the loopback test and in the link', () => {
  from('gpu-box.lan')
  expect(addressOf(' 127.0.0.1 ', 8580), 'loopback, seen remotely').toEqual({
    local: true,
  })
  expect(url(' 10.0.0.9 ')).toBe('http://10.0.0.9:8580/')
  from('localhost')
  expect(url(' 127.0.0.1')).toBe('http://localhost:8580/')
  from('gpu-box.lan')
  expect(url(' 0.0.0.0 '), 'a wildcard with spaces').toBe(
    'http://gpu-box.lan:8580/',
  )
})

test('24 A4b: an IPv6 zone id is percent-encoded in the link: fe80::1%eth0 is written %25eth0', () => {
  from('gpu-box.lan')
  expect(url('fe80::1%eth0')).toBe('http://[fe80::1%25eth0]:8580/')
})

test('23 A4.2: no port gives no address, and a loopback host seen from another host is the local line', () => {
  from('gpu-box.lan')
  expect(addressOf('10.0.0.9', 0)).toBeNull()
  expect(addressOf('::1', 8580)).toEqual({ local: true })
  expect(addressOf(null, 8580), 'no host counts as loopback').toEqual({
    local: true,
  })
})

test('LO4.1: a name with an empty label, or one that starts with a dot, gives no link', () => {
  from('gpu-box.lan')
  for (const host of ['a..b', '.', '..', '.lan'])
    expect(url(host), `"${host}" has no link`).toBeUndefined()
})

test('LO4.1: an all-numeric dotted name that is no IPv4 address gives no link', () => {
  from('gpu-box.lan')
  for (const host of ['999.1.1.1', '256.0.0.1'])
    expect(url(host), `"${host}" has no link`).toBeUndefined()
})

test('LO4.1: IPv6 brackets must come in pairs: an open or a shut one alone gives no link', () => {
  from('gpu-box.lan')
  for (const host of ['[2001:db8::1', '2001:db8::1]'])
    expect(url(host), `"${host}" has no link`).toBeUndefined()
})

test('LO4.1: the forms the manager resolves keep their link: a trailing dot (a rooted name), a bracketed IPv6 literal', () => {
  from('gpu-box.lan')
  expect(url('example.com.')).toBe('http://example.com.:8580/')
  expect(url('[2001:db8::1]')).toBe('http://[2001:db8::1]:8580/')
})
