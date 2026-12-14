// fe/src/ElsewhereBreak80.test.tsx
// Brief 80 (fe/briefs/80-polish-leftovers.md), criterion 80.4a: the clash
// value inside the "Changed elsewhere to {0}." line breaks after its
// separators. `ElsewhereValue` is the line's private value span (Field.tsx),
// so the test renders the exported line that wraps it (`ElsewhereLine`) and
// pins the `<wbr>`s inside `span.mono`: one after each `/`, `-`, `_` and `=`,
// none after any other character, and the value text unchanged.
import { render } from '@testing-library/react'
import { expect, test } from 'vitest'
import { ElsewhereLine } from './Field.tsx'

const SEP = /[/=_-]/

/** A value with all four separators, a comma and a dot that are no
 * separators, and a trailing separator. */
const VALUE = 'blk_0.1/ffn-up_exps=2,3-'

function line(value: string | null) {
  const { container } = render(
    <ElsewhereLine
      label="Some field"
      elsewhere={{ id: 'some-field-elsewhere', value, onUse: () => {} }}
    />,
  )
  return container
}

test('80.4a: the clash value carries a break hint after each /, - and _ and =, and none elsewhere', () => {
  const span = line(VALUE).querySelector('span.mono')
  expect(span, 'the value sits in the monospace span').not.toBeNull()
  const wanted = [...VALUE].filter((c) => SEP.test(c)).length
  let text = ''
  let last = ''
  let wbrs = 0
  for (const node of span!.childNodes) {
    if (node.nodeType === Node.TEXT_NODE) {
      const t = node.textContent ?? ''
      text += t
      if (t.length > 0) last = t[t.length - 1]!
    } else if (node.nodeName === 'WBR') {
      wbrs += 1
      expect(
        SEP.test(last),
        `the break hint sits after a separator, not after "${last}"`,
      ).toBe(true)
    }
  }
  expect(text, 'the value reads as one run, the hints add no text').toBe(VALUE)
  expect(wbrs, 'one break hint after each of the six separators').toBe(wanted)
})
