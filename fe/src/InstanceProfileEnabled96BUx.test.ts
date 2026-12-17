// Brief 96, sub-slice B, criteria 96.22 and 96.23 (fe/briefs/96-configuration-
// enabled.md): the UX check's five states for the enabled flag, appended after
// the existing instance profile states, each with a where-it-lands probe that
// reads scrollWidth against clientWidth; and the stub answers the new flag and
// the refusal. The pins read the sources as text, the way the other *Ux.test.ts
// files do: the Playwright runs are the designer's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)
const stubPy = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'stub.py'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

/** The start index of a state's declaration; -1 when absent. */
function stateAt(name: string): number {
  return checkJs.indexOf(`name: '${name}',`)
}

/** The probe a state names, looked up in the PROBES table to its function body. */
function probeBodyOf(state: string): string {
  const key = /probe:\s*'([^']+)'/.exec(state)?.[1]
  if (key === undefined) return ''
  const fn = new RegExp(`'${key}': (\\w+)`).exec(checkJs)?.[1]
  if (fn === undefined) return ''
  const start = checkJs.indexOf(`async function ${fn}(`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n}\n', start))
}

const NEW_STATES = [
  'ip-enabled-table',
  'ip-enabled-all-off',
  'ip-enabled-offer',
  'entry-enabled',
  'used-by-disabled',
]

describe('96.22: the UX check states for the enabled flag', () => {
  test.each(NEW_STATES)('96.22: the state %s is in check.js', (name) => {
    expect(stateBlock(name), 'the state is in check.js').not.toBe('')
  })

  test('96.22: the five states come after every existing instance profile state, never before them', () => {
    const lastInstance = checkJs.lastIndexOf("name: 'instance-profile")
    const lastModel = checkJs.lastIndexOf("name: 'model-profile")
    for (const name of NEW_STATES) {
      expect(
        stateAt(name),
        `${name} after the instance profile states`,
      ).toBeGreaterThan(lastInstance)
      expect(
        stateAt(name),
        `${name} after the model profile states`,
      ).toBeGreaterThan(lastModel)
    }
  })

  test.each(NEW_STATES)(
    '96.22: the probe of %s measures a sideways scroll (scrollWidth against clientWidth)',
    (name) => {
      const probe = probeBodyOf(stateBlock(name))
      expect(probe, 'the state names a probe in the PROBES table').not.toBe('')
      expect(probe).toMatch(/scrollWidth/)
      expect(probe).toMatch(/clientWidth/)
    },
  )

  test('96.22: ip-enabled-table reads the Enabled column head and one switched-off row, and the all-disabled line is absent', () => {
    const state = stateBlock('ip-enabled-table')
    expect(state).toMatch(/#\/profiles\/instance\/(default|coder)/)
    expect(state).toMatch(/S\['instance-profile-models-column-enabled'\]/)
    // Brief 104 (38.3, 38.4): the Off word is hidden below 480 px, so the marker is the
    // switched-off row; the absent line is `absent: true` (count 0 can never pass).
    expect(state).toMatch(/main tbody tr\[data-enabled="false"\]/)
    expect(state).toMatch(
      /S\['instance-profile-models-all-disabled'\][\s\S]{0,80}?absent:\s*true/,
    )
  })

  test('96.22: ip-enabled-all-off shows the all-disabled line on default or coder, not office', () => {
    const state = stateBlock('ip-enabled-all-off')
    expect(state).toMatch(/#\/profiles\/instance\/(default|coder)/)
    expect(state).not.toContain('#/profiles/instance/office')
    expect(state).toMatch(/S\['instance-profile-models-all-disabled'\]/)
  })

  test('96.22: ip-enabled-offer clicks an enabled Switch on a running profile, then shows the disabled status and the Restart offer', () => {
    const state = stateBlock('ip-enabled-offer')
    expect(state, 'a click step').toMatch(/click:\s*`/)
    expect(state).toMatch(/S\['instance-profile-model-disabled-done'\]/)
    expect(state).toMatch(/S\['restart-offer-button'\]/)
  })

  test('96.22: entry-enabled opens a disabled entry and expects the field, its Off word and the two lines', () => {
    const state = stateBlock('entry-enabled')
    expect(state).toMatch(/#\/profiles\/instance\/[^/']+\/models\//)
    expect(state).toMatch(/S\['instance-profile-entry-enabled-label'\]/)
    expect(state).toMatch(/S\['instance-profile-model-enabled-off'\]/)
    expect(state).toMatch(/S\['instance-profile-model-enabled-hint'\]/)
    expect(state).toMatch(/S\['instance-profile-entry-enabled-note'\]/)
  })

  test('96.22: used-by-disabled expects the (disabled) tag from its S key', () => {
    const state = stateBlock('used-by-disabled')
    expect(state).toMatch(/#\/profiles\/model\//)
    expect(state).toMatch(/S\['instance-profile-model-disabled-tag'\]/)
  })

  test('96.22: no state expects a bare S[...].replace: a missing key reads undefined, not a throw', () => {
    for (const name of NEW_STATES) {
      expect(stateBlock(name), name).not.toMatch(/S\['[a-z0-9-]+'\]\.replace\(/)
    }
  })
})

describe('96.23: the stub', () => {
  test('96.23: stub.py answers the switch route of an entry, PUT .../models/{m}/enabled', () => {
    expect(stubPy, 'the route is in the stub').toMatch(
      /\/models\/[^\s'"]*\/enabled/,
    )
  })

  test('96.23: stub.py refuses the switch on /__set?enable=refuse', () => {
    expect(stubPy, 'the refusal word is in the stub').toMatch(
      /enable=refuse|enable[^\n]*refuse/,
    )
  })
})
