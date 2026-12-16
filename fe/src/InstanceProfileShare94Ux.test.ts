// Brief 94, section 6 (fe/briefs/94-moe-cache-cpu-share.md): the UX check's
// states for the entry page's "MoE cache CPU share" row. The check itself
// (fe/ux/check.js, the Playwright runs) is the designer's; these pins read its
// source the way InstanceProfileServerSwitch90cUx.test.ts does: each state
// exists with its hash and its expects, and the words are read through S[key].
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

describe('94 section 6: the share row with the off note', () => {
  test('94.13 (section 6): a state shows the share row of the entry with the off note', () => {
    const state = stateBlock('instance-profile-entry-share')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toContain("hash: '#/profiles/instance/default/models/")
    expect(state).toMatch(/S\['model-profile-moe-cache-share'\]/)
    expect(state).toMatch(/S\['model-profile-moe-cache-share-off'\]/)
  })
})

describe('94 section 6: the share row with a typed 2 and its error', () => {
  test('94.13 (section 6): a state types 2 into the share and shows field-error-share', () => {
    const state = stateBlock('instance-profile-entry-share-error')
    expect(state, 'the state is in check.js').not.toBe('')
    expect(state).toMatch(/fill:\s*'[^']*moe-cache-cpu-share[^']*'/)
    expect(state).toMatch(/value:\s*'2'/)
    expect(state).toMatch(/S\['field-error-share'\]/)
  })
})
