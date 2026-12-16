// Brief 88, slice 88a (fe/briefs/88-shadows.md, criterion 88.1): the suggested
// name of a Shadow, one pure function. The page's prefill, which feeds it the
// names of the rows of this instance profile, is pinned in Shadows88a.test.tsx.
// The module is `src/shadowNames.ts` (the coder's choice of place; the brief
// names none): `suggestShadowName(original, taken)`.
import { describe, expect, test } from 'vitest'
import { suggestShadowName } from './shadowNames.ts'

describe('88.1: the suggested Shadow name', () => {
  test('88.1: the original is the suggestion while no taken name equals it', () => {
    expect(suggestShadowName('Qwen3-27B', [])).toBe('Qwen3-27B')
    expect(suggestShadowName('Qwen3-27B', ['Gemma3-4B'])).toBe('Qwen3-27B')
  })

  test('88.1: a taken original gives _cp01, the comparison ignoring letter case', () => {
    expect(suggestShadowName('Qwen3-27B', ['QWEN3-27B'])).toBe('Qwen3-27B_cp01')
  })

  test('88.1: the first free suffix wins, so a gap is filled before the next number', () => {
    expect(
      suggestShadowName('Qwen3-27B', ['Qwen3-27B', 'Qwen3-27B_cp02']),
    ).toBe('Qwen3-27B_cp01')
    expect(
      suggestShadowName('Qwen3-27B', ['Qwen3-27B', 'Qwen3-27B_CP01']),
    ).toBe('Qwen3-27B_cp02')
  })

  test('88.1: after _cp99 the suffix has three digits, _cp100', () => {
    const taken = ['Qwen3-27B']
    for (let n = 1; n <= 99; n++)
      taken.push(`Qwen3-27B_cp${String(n).padStart(2, '0')}`)
    expect(suggestShadowName('Qwen3-27B', taken)).toBe('Qwen3-27B_cp100')
  })

  test('88.1: a name with a space is suggested as typed, not cleaned', () => {
    expect(suggestShadowName('Qwen 3', ['Qwen 3'])).toBe('Qwen 3_cp01')
  })
})
