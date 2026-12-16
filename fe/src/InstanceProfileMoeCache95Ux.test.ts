// Brief 95, section 5 (fe/briefs/95-moe-cache-editable.md): the UX check's states
// for the entry page's "MoE cache" row. The check itself (fe/ux/check.js, the
// Playwright runs) is the designer's; these pins read its source the way
// InstanceProfileShare94Ux.test.ts does: each state exists with its hash, its
// fill and its expects, and the words are read through S[key].
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { describe, expect, test } from 'vitest'

const checkJs = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)

/** One state of STATES, from its name to the end of its object; '' when absent. */
function stateBlock(name: string): string {
  const start = checkJs.indexOf(`name: '${name}',`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n  },', start))
}

describe('95 section 5: the MoE cache row on the entry page', () => {
  test('95.13 (section 5, state 1): the cache is enabled, 512 is typed, and the share off note goes', () => {
    const state = stateBlock('instance-profile-entry-moe-cache')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/default/models/")
    expect(state).toMatch(/fill:\s*'[^']*moe-cache-mib[^']*'/)
    expect(state).toMatch(/value:\s*'512'/)
    expect(state, 'the retired note is not expected').not.toMatch(/moe-later/)
    expect(state).toMatch(/S\['model-profile-moe-cache-share-off'\]/)
  })
})

describe('95 section 5: the MoE cache row with split mode tensor', () => {
  test('95.13 (section 5, state 2): the cache is 512 and the split mode is set to tensor in a script step, then the tensor note shows', () => {
    const state = stateBlock('instance-profile-entry-moe-cache-tensor')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/default/models/")
    expect(state).toMatch(/fill:\s*'[^']*moe-cache-mib[^']*'/)
    expect(state).toMatch(/value:\s*'512'/)
    expect(state, 'the split mode is set by a script step').toMatch(/script:/)
    expect(state).toMatch(/S\['model-profile-moe-cache-tensor-note'\]/)
  })
})

describe('95 section 5: the MoE cache row with a typed -1', () => {
  test('95.13 (section 5, state 3): -1 is typed into the cache and the minimum error shows under it', () => {
    const state = stateBlock('instance-profile-entry-moe-cache-error')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/default/models/")
    expect(state).toMatch(/fill:\s*'[^']*moe-cache-mib[^']*'/)
    expect(state).toMatch(/value:\s*'-1'/)
    expect(state).toMatch(/S\['field-error-number-min'\]/)
  })
})
