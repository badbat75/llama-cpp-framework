// Brief 87, slice 87f (fe/briefs/87-instance-profile-polish.md, section 87f,
// criteria 87.1 to 87.2): the UX check's load() (fe/ux/check.js) resets every
// stub key to its stub default before a state's own `set`, so a state never
// reads a value a state before it left behind. The pins read the two sources
// as text, as UxCheckKeys.test.ts does.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const uxDir = join(import.meta.dirname, '..', 'ux')
const stub = readFileSync(join(uxDir, 'stub.py'), 'utf8')
const check = readFileSync(join(uxDir, 'check.js'), 'utf8')

/** The stub's STATE dict as key to default, from its `"key": "value",` lines.
 * The count check fails when a dict line does not parse, so no key is skipped
 * without a red. */
function stubDefaults(): Map<string, string> {
  const from = stub.indexOf('\nSTATE = {')
  expect(from, 'stub.py has the STATE dict').toBeGreaterThan(-1)
  const to = stub.indexOf('\n}\n', from)
  expect(to, 'the STATE dict closes at column 0').toBeGreaterThan(from)
  const block = stub.slice(from, to)
  const defaults = new Map<string, string>()
  for (const m of block.matchAll(/^ {4}"([a-z0-9]+)": "([^"]*)",/gm)) {
    defaults.set(m[1]!, m[2]!)
  }
  const lines = block.match(/^ {4}"/gm) ?? []
  expect(defaults.size, 'every STATE line parses as key and value').toBe(
    lines.length,
  )
  return defaults
}

/** The default reset query of load() as ordered [key, value] pairs. */
function resetPairs(): [string, string][] {
  const from = check.indexOf('async function load(')
  expect(from, 'check.js has load()').toBeGreaterThan(-1)
  const m = check
    .slice(from)
    .match(/for \(const q of \[\s*'(session=admin[^']*)'/)
  expect(m, 'load() has its default reset query').not.toBeNull()
  return m![1]!.split('&').map((pair) => {
    const at = pair.indexOf('=')
    return [pair.slice(0, at), pair.slice(at + 1)]
  })
}

describe('ux/check.js load() resets the stub keys (87f)', () => {
  test('87.1: load() resets every key of the stub STATE dict, and no other key', () => {
    const reset = resetPairs().map(([key]) => key)
    expect([...new Set(reset)].sort()).toEqual(
      [...stubDefaults().keys()].sort(),
    )
  })

  test('87.1: each key appears once in the reset query', () => {
    const reset = resetPairs().map(([key]) => key)
    expect(reset.length, 'the query names each key once').toBe(
      new Set(reset).size,
    )
  })

  test.each(['inst', 'key', 'pool', 'removable', 'unfit'])(
    '87.1: load() resets %s to the stub default of the STATE dict',
    (key) => {
      const defaults = stubDefaults()
      expect(defaults.has(key), `${key} is a STATE key of the stub`).toBe(true)
      const reset = new Map(resetPairs())
      expect(reset.get(key), `${key} is in the reset query`).toBe(
        defaults.get(key),
      )
    },
  )

  test('87.1: every key the reset query names carries the stub default of the STATE dict', () => {
    const defaults = stubDefaults()
    const wrong = resetPairs().filter(
      ([key, value]) =>
        defaults.get(key) !== undefined && defaults.get(key) !== value,
    )
    expect(wrong).toEqual([])
  })

  test('87.2: the stub STATE dict holds the placement key, defaulting to default', () => {
    expect(stubDefaults().get('placement')).toBe('default')
  })

  test('87.2: load() resets placement to its default, default', () => {
    expect(new Map(resetPairs()).get('placement')).toBe('default')
  })
})
