// UX check filters (fe/ux/select.js, used by fe/ux/check.js): UX_STATES,
// UX_BROWSERS and UX_SHARDS. select.js is CommonJS like check.js, so the test
// loads it with createRequire. Failure paths come first in each block.
import { createRequire } from 'node:module'
import { describe, expect, test } from 'vitest'

const require = createRequire(import.meta.url)
const select = require('../ux/select.js') as {
  selectStates: (all: { name: string }[], spec?: string) => { name: string }[]
  selectBrowsers: (spec?: string) => string[]
  selectShards: (spec?: string) => number
  deal: <T>(items: T[], k: number) => T[][]
}

const states = (...names: string[]) => names.map((name) => ({ name }))
const names = (list: { name: string }[]) => list.map((s) => s.name)
const ALL = states(
  'overview',
  'pick',
  'picker-spacing',
  'picker-geometry',
  'server-profile',
)

describe('UXF selectStates (UX_STATES)', () => {
  test('UXF.1: an exact item that matches no state throws, naming the item', () => {
    expect(() => select.selectStates(ALL, 'no-such-state')).toThrow(
      /no-such-state/,
    )
  })

  test('UXF.1: a prefix item that matches no state throws, naming the item', () => {
    expect(() => select.selectStates(ALL, 'zzz*')).toThrow(/zzz\*/)
  })

  test('UXF.1: one unknown item among matching ones still throws, naming it', () => {
    expect(() => select.selectStates(ALL, 'overview,no-such-state')).toThrow(
      /no-such-state/,
    )
  })

  test('UXF.1: a spec of separators only is an error, never an empty pass', () => {
    expect(() => select.selectStates(ALL, ' , ')).toThrow(/UX_STATES/)
  })

  test('UXF.1: an exact item selects only the state of that name', () => {
    expect(names(select.selectStates(ALL, 'pick'))).toEqual(['pick'])
  })

  test('UXF.1: a prefix item ending in * selects every state starting with it', () => {
    expect(names(select.selectStates(ALL, 'picker*'))).toEqual([
      'picker-spacing',
      'picker-geometry',
    ])
  })

  test('UXF.1: overlapping items select each state once, in the order of all', () => {
    expect(names(select.selectStates(ALL, 'picker*,picker-geometry'))).toEqual([
      'picker-spacing',
      'picker-geometry',
    ])
  })

  test('UXF.1: whitespace around items is ignored', () => {
    expect(names(select.selectStates(ALL, ' pick , server* '))).toEqual([
      'pick',
      'server-profile',
    ])
  })

  test.each([undefined, ''])(
    'UXF.1: an unset or empty spec (%j) selects every state',
    (spec) => {
      expect(names(select.selectStates(ALL, spec))).toEqual(names(ALL))
    },
  )
})

describe('UXF selectBrowsers (UX_BROWSERS)', () => {
  test('UXF.2: an unknown browser name throws, naming it', () => {
    expect(() => select.selectBrowsers('chromium,safari')).toThrow(/safari/)
  })

  test('UXF.2: a spec of separators only is an error, never an empty pass', () => {
    expect(() => select.selectBrowsers(' , ')).toThrow(/UX_BROWSERS/)
  })

  test('UXF.2: an unset spec selects all three browsers in the check order', () => {
    expect(select.selectBrowsers(undefined)).toEqual([
      'chromium',
      'firefox',
      'webkit',
    ])
  })

  test('UXF.2: a subset comes back in the check order, each browser once', () => {
    expect(select.selectBrowsers('webkit,chromium,webkit')).toEqual([
      'chromium',
      'webkit',
    ])
  })
})

describe('UXF selectShards (UX_SHARDS)', () => {
  test.each(['0', '-1', 'x', '1.5'])(
    'UXF.3: a non-positive or non-integer count (%s) throws',
    (spec) => {
      expect(() => select.selectShards(spec)).toThrow(/UX_SHARDS/)
    },
  )

  test('UXF.3: an unset count defaults to 4 workers per browser', () => {
    expect(select.selectShards(undefined)).toBe(4)
  })

  test('UXF.3: a positive integer is the worker count', () => {
    expect(select.selectShards('2')).toBe(2)
  })

  test('UXF.3: the cap of 16 workers is accepted', () => {
    expect(select.selectShards('16')).toBe(16)
  })

  test('UXF.3: above the cap of 16 workers throws, naming UX_SHARDS', () => {
    expect(() => select.selectShards('17')).toThrow(/UX_SHARDS/)
  })
})

describe('UXF deal (states to shards)', () => {
  const many = Array.from({ length: 309 }, (_, i) => `state-${i}`)

  test.each([1, 3, 4, 7])(
    'UXF.4: every state lands in exactly one of %i shards',
    (k) => {
      const shards = select.deal(many, k)
      expect(shards).toHaveLength(k)
      expect(shards.flat().sort()).toEqual([...many].sort())
    },
  )

  test('UXF.4: a count below one throws', () => {
    expect(() => select.deal(many, 0)).toThrow(/shards/)
  })

  test('UXF.4: more shards than states still deals each state once', () => {
    const shards = select.deal(['a'], 3)
    expect(shards.flat()).toEqual(['a'])
  })

  test('UXF.4: shards are dealt round-robin, sizes differ by at most one', () => {
    const shards = select.deal(['a', 'b', 'c', 'd', 'e'], 2)
    expect(shards).toEqual([
      ['a', 'c', 'e'],
      ['b', 'd'],
    ])
    const sizes = select.deal(many, 4).map((s: string[]) => s.length)
    expect(Math.max(...sizes) - Math.min(...sizes)).toBeLessThanOrEqual(1)
  })
})
