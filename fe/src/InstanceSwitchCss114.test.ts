// Brief 114 (S114.5, S114.7) as the full UX check amends them: the switch
// select's floor is `min(12rem, 100%)` (a bare 12rem beat `max-width: 100%` at
// 320 px with 200 % text and scrolled the page sideways), and the empty status
// line inside a `.field` keeps no margin, never display none (a live region
// that is removed is not announced, 4.1.3). index.css is read as text.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'
import { declOf, parts, rulesOf } from './test/css.ts'

const RULES = rulesOf(
  readFileSync(join(import.meta.dirname, 'index.css'), 'utf8'),
)
const flat = (v: string | undefined) => (v ?? '').replace(/\s+/g, ' ').trim()

test('114 S114.5: the switch select sets min-width: min(12rem, 100%) and keeps max-width: 100%', () => {
  const rules = RULES.filter(
    (r) =>
      !r.inAt &&
      parts(r.selector).some(
        (s) => s.startsWith('.field-control > select') && s.includes('-switch'),
      ),
  )
  expect(rules.length, 'a rule for the switch select').toBeGreaterThan(0)
  expect(rules.map((r) => flat(declOf(r.body, 'min-width')))).toContain(
    'min(12rem, 100%)',
  )
  expect(rules.map((r) => flat(declOf(r.body, 'max-width')))).toContain('100%')
})

test("114 S114.7: .field > p[role='status']:empty has margin 0 and is never display none", () => {
  const rules = RULES.filter(
    (r) =>
      !r.inAt &&
      parts(r.selector).some(
        (s) => s.replace(/"/g, "'") === ".field > p[role='status']:empty",
      ),
  )
  expect(rules, 'one rule for the empty status in a field').toHaveLength(1)
  expect(flat(declOf(rules[0]!.body, 'margin'))).toMatch(/^0(px)?$/)
  expect(
    declOf(rules[0]!.body, 'display'),
    'never display none',
  ).toBeUndefined()
})
