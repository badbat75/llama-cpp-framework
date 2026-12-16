// Brief 86, slice 86b, 86.10 (fe/briefs/86-instance-profile-follow-ups.md): the
// Placement cell of the Model profiles table of an instance profile (the second
// column, `.instance-profile-models td:nth-child(2)`) wraps: a long device list
// breaks at ", " or anywhere, so a long id cannot widen the table (CSS Text 3,
// overflow-wrap: anywhere). The file reads index.css as text, the way
// Reflow85b.test.ts does (comments dropped, the same rule regex, the depth from
// the braces before a rule).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { flat: string; body: string; at: number; depth: number }

const opened = (upto: number): number =>
  (CSS.slice(0, upto).match(/\{/g) ?? []).length -
  (CSS.slice(0, upto).match(/\}/g) ?? []).length

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  flat: m[1].trim().replace(/\s+/g, ' '),
  body: m[2],
  at: m.index ?? 0,
  depth: opened(m.index ?? 0),
}))

const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val
}

const declared = (body: string): string[] =>
  body
    .split(';')
    .map((d) => d.slice(0, d.indexOf(':')).trim())
    .filter((name) => name !== '' && !name.startsWith('--'))

const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

// 90.12 moved the Placement cell to the third column (the Model cell is the second).
const PLACEMENT = '.instance-profile-models td:nth-child(3)'
const BASE = '.instance-profile-models th, .instance-profile-models td'

// The top-level rules whose selector is exactly the Placement cell's.
// The Model and Placement cells share one rule since 90.12, so the match is by
// the selector part, not the whole selector (the Placement part is the one).
const placementRules = (): Rule[] =>
  RULES.filter(
    (r) =>
      r.depth === 0 &&
      r.flat
        .split(',')
        .map((s) => s.trim())
        .includes(PLACEMENT),
  )

test('86.10: the Placement cell has one top-level rule, and it sets overflow-wrap: anywhere and nothing else', () => {
  const list = placementRules()
  expect(
    list.length,
    'one rule for `.instance-profile-models td:nth-child(3)` (brief 86.10, moved by 90.12: the cell wraps a long device list anywhere, so a long id cannot widen the table)',
  ).toBe(1)
  const rule = list[0]
  expect(
    norm(prop(rule.body, 'overflow-wrap')),
    'overflow-wrap: anywhere (CSS Text 3: the break may fall between any two letters when no other break point fits)',
  ).toBe('anywhere')
  expect(
    declared(rule.body),
    'the rule declares overflow-wrap only: the cell stays wrapping, not nowrap',
  ).toEqual(['overflow-wrap'])
})

test('86.10: the Placement cell rule wins over the base rule of the table cells by specificity, whatever the order', () => {
  const base = RULES.filter((r) => r.depth === 0 && r.flat === BASE)
  expect(base.length, 'the base rule of the table cells exists').toBe(1)
  const [rule] = placementRules()
  expect(rule, 'the Placement cell rule exists').toBeDefined()
  // The base sets overflow-wrap: normal; the cell's selector has one more
  // element than the base's `td`, so its (0,2,1) beats the base's (0,1,1).
  const specificity = (sel: string): number =>
    sel.split(/\s+/).reduce((n, part) => {
      const classes = (part.match(/\.[\w-]+/g) ?? []).length
      const types = (part.match(/(^|[\s>+~])[a-z][\w-]*/g) ?? []).length
      const pseudo = (part.match(/:[a-z-]+\([^)]*\)|:[a-z-]+/g) ?? []).length
      return n + classes + pseudo + types
    }, 0)
  // The base rule's own `td` selector, taken from index.css (not hand-written).
  const baseTd = base[0].flat
    .split(',')
    .map((s) => s.trim())
    .find((s) => /(^|\s)td$/.test(s))
  expect(baseTd, 'the base rule has a `td` selector').toBeDefined()
  expect(
    specificity(PLACEMENT),
    'the cell selector is more specific than the base rule',
  ).toBeGreaterThan(specificity(baseTd!))
})
