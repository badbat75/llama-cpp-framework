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

// GQ5c: a state that shows the keyless Notice (gwopen=network) must list no
// keys, else the table above contradicts it. The stub's empty list is
// `gwkeys=empty` (stub.py), the brief's `none` is not a value it knows.
describe('ux/check.js gateway keyless states (GQ5c)', () => {
  test('every gwopen=network state also sets gwkeys=empty', () => {
    const sets = [
      ...checkJs.matchAll(/set: '([^']*gwopen=network[^']*)'/g),
    ].map((m) => m[1]!)
    expect(sets.length, 'the network states').toBeGreaterThanOrEqual(3)
    expect(sets.filter((s) => !/(^|&)gwkeys=empty(&|$)/.test(s))).toEqual([])
  })
})

// Brief 50 (CM7f, 50.11): the geometry state with a drafter picked. The stub's
// folder holds the drafter (46.1), and the saved draft sits outside it.
describe('ux/check.js picker drafter state (brief 50)', () => {
  const stub = readFileSync(
    join(import.meta.dirname, '..', 'ux', 'stub.py'),
    'utf8',
  )

  test('50.11: model-profile-picker-drafter runs the picker-geometry probe on the admin session, picks a folder drafter in the Draft model picker and waits for the changed bar', () => {
    const start = checkJs.indexOf("name: 'model-profile-picker-drafter'")
    expect(start, 'the state is in the check').toBeGreaterThan(-1)
    const block = checkJs.slice(start, checkJs.indexOf('\n  },', start))
    expect(block, 'the probe').toMatch(/probe: 'picker-geometry'/)
    expect(block, 'the session').toMatch(/set: 'session=admin'/)
    expect(block, 'the drafter picked in the Draft model picker').toMatch(
      /Draft model[\s\S]*Qwen3-27B-mtp/,
    )
    expect(block, 'waits for the changed bar').toMatch(
      /then: 'main \.source-picker\.changed'/,
    )
  })

  test('50.11: the stub folder holds a drafter file that is not the saved draft', () => {
    expect(stub, 'the folder drafter of 46.1').toContain(
      'qwen/Qwen3-27B-mtp-Q8_0.gguf',
    )
    expect(stub, 'the saved draft sits outside the folder').toContain(
      '/srv/elsewhere/draft-0.5b.gguf',
    )
  })
})
