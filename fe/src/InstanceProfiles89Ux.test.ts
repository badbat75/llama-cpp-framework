// Brief 89, criterion 89.7 (fe/briefs/89-instance-profile-list-count.md): the
// UX check's `instance-profiles` list at 320 px expects the coder row's muted
// line to say "4 configurations" (the stub's count for coder, 89.1), so a
// regression to the originals' count (3) fails the check. The count is read by
// the narrow probe `instanceListNarrow` (the state only names the probe), so
// the pin reads the probe's source the way the other *Ux.test.ts files do.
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

/** The narrow probe `instanceListNarrow`, from its declaration to its closing brace; '' when absent. */
function probeBlock(name: string): string {
  const start = checkJs.indexOf(`async function ${name}(`)
  if (start < 0) return ''
  return checkJs.slice(start, checkJs.indexOf('\n}\n', start))
}

describe('89.7: the instance-profiles list probe', () => {
  test('89.7: the probe expects the coder row to read "4 configurations" (the stub count, not the originals)', () => {
    const probe = probeBlock('instanceListNarrow')
    expect(probe, 'the probe is in check.js').not.toBe('')
    expect(
      probe,
      "the probe builds the configurations text from its key with '4'",
    ).toMatch(
      /S\['instance-profiles-configurations-count'\]\.replace\(\s*'\{0\}',\s*'4',?\s*\)/,
    )
    expect(
      probe,
      "the probe checks the coder row's count element for that text",
    ).toMatch(/instance-profile-count[\s\S]{0,300}?(?:===|!==)\s*want\b/)
    expect(
      probe,
      'no substring match on the count (14 configurations is not 4)',
    ).not.toMatch(/includes\(want\)/)
  })

  test('89.7: the probe reads the count from .instance-profile-count, not from the whole second line', () => {
    const probe = probeBlock('instanceListNarrow')
    expect(probe, 'the probe reads the count element').toMatch(
      /querySelector\(\s*'\.instance-profile-count'\s*\)/,
    )
    expect(probe, 'no coder check on the whole line').not.toMatch(
      /word\(line\)\.includes\(want\)/,
    )
  })

  test('89.4: the probe\'s fold check expects no " · " separator between the link and the count (R2)', () => {
    expect(
      probeBlock('instanceListNarrow'),
      'no separator in the fold check',
    ).not.toContain(' · ')
  })

  test('89.7: nothing waits on the retired model count words (the state or the probe)', () => {
    const state = stateBlock('instance-profiles')
    expect(state, 'the state is in STATES').not.toBe('')
    expect(state, 'no models-count key in the state').not.toMatch(
      /instance-profiles-models-count/,
    )
    expect(
      probeBlock('instanceListNarrow'),
      'no models-count key in the probe',
    ).not.toMatch(/instance-profiles-models-count/)
  })
})
