// The select box's own padding (fe/src/index.css): the shared field rule of the
// text inputs and selects sets its height through min-height, and a bare
// `select` rule after it sets the block padding of the select alone. Read as
// text, the way Reflow.test.ts reads index.css.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

/** Every rule of the sheet (comments out): its selectors, its body and where it starts. */
const RULES = [
  ...CSS.replace(/\/\*[\s\S]*?\*\//g, '').matchAll(/([^{}]+)\{([^{}]*)\}/g),
].map((m) => ({
  selectors: m[1]!.split(',').map((s) => s.trim()),
  body: m[2]!,
  at: m.index,
}))

test('select field: a bare select rule sets the block padding of the select, after the shared field rule', () => {
  const shared = RULES.find(
    (r) =>
      r.selectors.includes("input[type='text']") &&
      r.selectors.includes('select'),
  )
  expect(shared, 'the shared field rule exists').toBeDefined()
  const bare = RULES.filter(
    (r) => r.selectors.length === 1 && r.selectors[0] === 'select',
  )
  expect(
    bare.some(
      (r) => r.at! > shared!.at! && /padding-block:\s*2px/.test(r.body),
    ),
    'a bare select rule after the shared field rule sets padding-block: 2px',
  ).toBe(true)
})

test('select field: no rule that selects a bare select declares height (min-height is the field height)', () => {
  const sized = RULES.filter((r) => r.selectors.includes('select'))
  expect(sized.length, 'the sheet has select rules').toBeGreaterThan(0)
  for (const r of sized)
    expect(r.body, `${r.selectors.join(', ')} declares height`).not.toMatch(
      /(^|[\s;])height\s*:/,
    )
})
