// Brief 88, slice 88c, criterion 88.30 (fe/briefs/88-shadows.md): the UX check's
// states for the Shadows. The check itself (fe/ux/check.js, the Playwright runs)
// is the designer's; these pins read its source: each brief state exists, reads
// its words through S[key]?.replace (never a bare .replace), and the retired
// states are gone. The test name cites the criterion.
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

const NEW_STATES = [
  'shadow-add-form',
  'shadow-add-taken',
  'shadow-add-done',
  'shadow-another-form',
  'shadow-another-done',
  'shadow-remove',
  'shadow-entry',
  'shadow-entry-missing',
  'model-profile-shadows',
  'model-profile-shadows-none',
]

describe('88.30: the new UX check states', () => {
  test.each(NEW_STATES)(
    '88.30: %s is a state of the check and reads its words through S[key]?.replace',
    (name) => {
      const block = stateBlock(name)
      expect(block, `the state ${name} is in STATES`).not.toBe('')
      expect(
        block,
        'a bare S[key].replace would throw before the page answers',
      ).not.toMatch(/S\['[^']+'\]\.replace\(/)
    },
  )

  test('88.30: shadow-add-form opens the add form of coder, picks Qwen3-27B and expects the prefill Qwen3-27B_cp02', () => {
    const block = stateBlock('shadow-add-form')
    expect(block).toMatch(/hash: '#\/profiles\/instance\/coder'/)
    expect(block).toMatch(/session=admin/)
    expect(block).toMatch(/Qwen3-27B_cp02/)
  })

  test('88.30: shadow-add-taken overtypes the name and waits for instance-profile-shadow-name-taken', () => {
    const block = stateBlock('shadow-add-taken')
    expect(block).toMatch(/qwen3-27b_CP01/)
    expect(block).toMatch(/instance-profile-shadow-name-taken/)
  })

  test('88.30: shadow-add-done waits for instance-profile-model-added and the new row Qwen3-27B_cp02', () => {
    const block = stateBlock('shadow-add-done')
    expect(block).toMatch(/instance-profile-model-added/)
    expect(block).toMatch(/Qwen3-27B_cp02/)
    expect(block).toMatch(/instance-profile-model-inline/)
  })

  test('88.30 (amended by 90.14): shadow-another-form opens the row Add another configuration of Qwen3-27B and expects its prefill', () => {
    const block = stateBlock('shadow-another-form')
    expect(block).toMatch(/Add another configuration/)
    expect(block).toMatch(/instance-profile-shadow-another-note/)
    expect(block).toMatch(/Qwen3-27B_cp02/)
  })

  test('88.30: shadow-another-done waits for instance-profile-model-added-copied', () => {
    expect(stateBlock('shadow-another-done')).toMatch(
      /instance-profile-model-added-copied/,
    )
  })

  test('88.30: shadow-remove removes Qwen3-27B_cp01 through its Confirm and waits for the removed status', () => {
    const block = stateBlock('shadow-remove')
    expect(block).toMatch(/Qwen3-27B_cp01/)
    expect(block).toMatch(/instance-profile-model-removed/)
  })

  test('88.30 (amended by 91.1): shadow-entry opens the Shadow entry by its stub id and expects the name field and the link to the model profile', () => {
    const block = stateBlock('shadow-entry')
    expect(block).toMatch(/#\/profiles\/instance\/coder\/models\/[0-9a-f]{8}/)
    expect(block).toMatch(/instance-profile-shadow-name/)
    expect(block).toMatch(/#instance-profile-entry-split a/)
  })

  test('88.30: shadow-entry-missing expects instance-profile-entry-missing for an unknown id, under the /models/ route', () => {
    const block = stateBlock('shadow-entry-missing')
    expect(block).toMatch(/#\/profiles\/instance\/coder\/models\//)
    expect(block).toMatch(/instance-profile-entry-missing/)
  })

  test('88.30 (92.10): model-profile-shadows expects two Shadow items and the Delete disabled with model-profile-delete-blocked, read as the Delete’s tip, not a visible line', () => {
    const block = stateBlock('model-profile-shadows')
    expect(block).toMatch(/Qwen3-27B/)
    expect(block).toMatch(/aria-disabled="true"/)
    expect(block).toMatch(/model-profile-delete-blocked/)
    // Brief 93.2: the two Shadows are the rows of the Used by table.
    expect(block).toMatch(/table\.used-by/)
    expect(block, '92.10: the Delete opens its tip by focus').toMatch(
      /focus: \{[^}]*on: '#model-profile-delete'[^}]*then: 'main \.hint-tip/,
    )
    expect(
      block,
      '92.10: the reason is no visible paragraph to wait for',
    ).not.toMatch(/main p:has-text/)
  })

  test('88.30: model-profile-shadows-none is the default model with no Shadow: Delete enabled, the none sentence', () => {
    const block = stateBlock('model-profile-shadows-none')
    expect(block).toMatch(/model-profile-placement-none/)
  })
})

describe('88.30: the retired UX check states are gone', () => {
  // Green today: they are absence rules, the day-one guard the brief asks for.
  test('88.30: no state of the check is named instance-profile-add-listed', () => {
    expect(checkJs).not.toMatch(/name: 'instance-profile-add-listed',/)
  })

  test('88.30: no state of the check is an instance-profile-duplicate state', () => {
    expect(checkJs).not.toMatch(/name: 'instance-profile-duplicate/)
  })

  test('88.30: the model-profile-placement-links and model-profile-placement-none states are gone', () => {
    expect(checkJs).not.toMatch(/name: 'model-profile-placement-links',/)
    expect(checkJs).not.toMatch(/name: 'model-profile-placement-none',/)
  })

  test('88.30: the check asks for no retired duplicate key (the Duplicate became Add another Shadow)', () => {
    expect(checkJs).not.toMatch(/S\['instance-profile-duplicate-/)
  })
})
