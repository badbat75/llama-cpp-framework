import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'
import strings from './strings/en_US.json'

// The UX check (ux/check.js) reads its expected texts as S['key'] from the
// strings file. A key it asks for that the file no longer has reads the text
// "undefined" or crashes the check at load, so every key it names must exist.
const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

describe('ux/check.js strings keys', () => {
  test('every S[key] the check reads is a key of en_US.json', () => {
    const keys = [...checkJs.matchAll(/\bS\[\s*'([^']+)'\s*\]/g)].map(
      (m) => m[1]!,
    )
    expect(keys.length, 'the check reads some keys').toBeGreaterThan(0)
    const known = new Set(Object.keys(strings))
    expect(
      [...new Set(keys)].filter((k) => !known.has(k)),
      'keys the check asks for that en_US.json lacks',
    ).toEqual([])
  })
})
