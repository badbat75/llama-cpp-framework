// Brief 87, slice 87b (fe/briefs/87-instance-profile-polish.md, 87.14): the
// link row `p.unlisted-actions` sits closer under the unlisted alert, by one
// top-level rule with the sheet's own spacing token. jsdom applies no
// stylesheet, so the file reads index.css as text, the way Reflow87c.test.ts
// does (comments dropped, rules by their selector and body).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { flat: string; body: string; topLevel: boolean }

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => {
  const at = m.index ?? 0
  const before = CSS.slice(0, at)
  const depth = [...before].reduce(
    (d, ch) => (ch === '{' ? d + 1 : ch === '}' ? d - 1 : d),
    0,
  )
  return {
    flat: m[1]!.trim().replace(/\s+/g, ' '),
    body: m[2]!,
    topLevel: depth === 0,
  }
})

const declarations = (body: string): string[] =>
  body
    .split(';')
    .map((d) => d.replace(/\s+/g, ' ').trim())
    .filter((d) => d !== '')

test('87.14: one top-level rule selects .unlisted-actions, with exactly margin-top: var(--space-2)', () => {
  const rules = RULES.filter((r) => r.flat.includes('unlisted-actions'))
  expect(rules.length, 'one rule names the link row (brief 87.14)').toBe(1)
  const rule = rules[0]!
  expect(rule.topLevel, 'the rule is top-level, not inside an at-rule').toBe(
    true,
  )
  expect(rule.flat, 'the rule selects the link row and nothing else').toBe(
    '.unlisted-actions',
  )
  expect(
    declarations(rule.body),
    'the one spacing: the sheet token above the link row',
  ).toEqual(['margin-top: var(--space-2)'])
})

test('87.14 (failure path): the spacing token is one the sheet defines', () => {
  const defined = RULES.some(
    (r) => r.topLevel && r.flat === ':root' && /--space-2\s*:/.test(r.body),
  )
  expect(defined, 'index.css defines --space-2 on :root').toBe(true)
})
