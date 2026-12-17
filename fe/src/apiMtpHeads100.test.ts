// Brief 100 (fe/briefs/100-model-mtp-head.md), slice M36b, criterion 100.1: the
// `info.mtpHeads` of the model-info read. The unit tests of `api.ts`'s parse:
// what `modelFacts` makes of `mtpHeads`. The page's use of it is
// `ModelProfileMtp100.test.tsx`.
import { describe, expect, test } from 'vitest'
import { parseModelInfo, type ModelFacts } from './api.ts'

const MODEL = '/var/lib/llama.cpp/models/qwen/Qwen3-27B-Q8_0.gguf'

/** The layer facts of a good reply (brief 19, section 0). */
const LAYERS = { blockCount: 64, moe: true, expertCount: 128, expertUsed: 8 }

/** The facts of a reply answering `info`, read: the read must answer facts. */
function factsOf(info: Record<string, unknown>): ModelFacts {
  const read = parseModelInfo({ model: MODEL, info, reason: null })
  expect(read, 'the read answers').not.toBeNull()
  const facts = (read as { facts?: ModelFacts }).facts
  expect(facts, 'the read answers facts, not a reason').toBeDefined()
  return facts!
}

describe('100.1: info.mtpHeads of the model-info read', () => {
  test('100.1: a whole number of heads reads as itself, 0 included', () => {
    expect(factsOf({ ...LAYERS, mtpHeads: 4 }).mtpHeads, 'four heads').toBe(4)
    expect(factsOf({ ...LAYERS, mtpHeads: 0 }).mtpHeads, 'no heads').toBe(0)
  })

  test('100.1: an absent, negative, fractional, text or null mtpHeads reads as 0, and the read still answers its facts', () => {
    const bad: [string, unknown][] = [
      ['absent', undefined],
      ['negative', -1],
      ['a fraction', 1.5],
      ['text', '4'],
      ['null', null],
    ]
    for (const [what, mtpHeads] of bad) {
      const facts = factsOf({ ...LAYERS, mtpHeads })
      expect(facts.mtpHeads, `${what}: 0 heads`).toBe(0)
      expect(facts.blockCount, `${what}: the layer facts stand`).toBe(64)
      expect(facts.moe, `${what}: the layer facts stand`).toBe(true)
    }
  })
})
