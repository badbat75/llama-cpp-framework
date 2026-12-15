// Brief 85, slice 85b, 85.12 (fe/briefs/85-duplicate-entry.md): at 320 px the
// first column of the Model profiles table of an instance profile breaks a
// long model name anywhere. The fix is CSS only: a `(max-width: 479px)` block,
// placed after the base rule that sets `overflow-wrap: normal` on every head
// and cell of `.instance-profile-models`, holds the first-column rule. The file
// reads index.css as text, the way Reflow.test.ts does (comments dropped, the
// same rule regex, depth from the braces before a rule).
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

const single = (list: Rule[], what: string): Rule => {
  if (list.length !== 1)
    throw new Error(
      `expected exactly one rule: ${what}, found ${list.length}` +
        (list.length ? ` (${list.map((r) => r.flat).join(' | ')})` : ''),
    )
  return list[0]
}

// The offset of the brace that closes the block whose header ends before
// `open`; the file's last offset when it is never closed.
const blockEnd = (open: number): number => {
  let depth = 0
  for (let i = CSS.indexOf('{', open); i >= 0 && i < CSS.length; i++) {
    if (CSS[i] === '{') depth++
    else if (CSS[i] === '}' && --depth === 0) return i
  }
  return CSS.length
}

const NARROW = '@media (max-width: 479px)'

// [start, end] of every (max-width: 479px) block, in file order.
const narrowBlocks = (): Array<[number, number]> => {
  const out: Array<[number, number]> = []
  for (let at = CSS.indexOf(NARROW); at >= 0; at = CSS.indexOf(NARROW, at + 1))
    out.push([at, blockEnd(at)])
  return out
}

const FIRST_COLUMN =
  '.instance-profile-models th:first-child, .instance-profile-models td:first-child'
const BASE = '.instance-profile-models th, .instance-profile-models td'

// The rules whose selector is the first-column pair, inside a 479px block.
const firstColumnInNarrow = (): Rule[] =>
  narrowBlocks().flatMap(([start, end]) =>
    RULES.filter((r) => r.at > start && r.at < end && r.flat === FIRST_COLUMN),
  )

test('85.12: a (max-width: 479px) block holds the first-column rule of .instance-profile-models, as one rule for its th and td', () => {
  expect(
    firstColumnInNarrow().length,
    'the 320 px block: `.instance-profile-models th:first-child, .instance-profile-models td:first-child { overflow-wrap: anywhere; }` inside `@media (max-width: 479px)` (brief 85.12, amended: CSS only)',
  ).toBe(1)
})

test('85.12: the first-column rule sets overflow-wrap: anywhere and nothing else', () => {
  const rule = single(
    firstColumnInNarrow(),
    'the first-column rule in a 479px block',
  )
  expect(
    norm(prop(rule.body, 'overflow-wrap')),
    'a long model name breaks at any letter in the first column at 320 px (CSS Text 3 overflow-wrap: anywhere)',
  ).toBe('anywhere')
  expect(declared(rule.body), 'the rule declares overflow-wrap only').toEqual([
    'overflow-wrap',
  ])
})

test('85.12: the first-column rule comes after the base rule of .instance-profile-models th, td in source order', () => {
  const rule = single(
    firstColumnInNarrow(),
    'the first-column rule in a 479px block',
  )
  const base = single(
    RULES.filter((r) => r.depth === 0 && r.flat === BASE),
    'the top-level base rule .instance-profile-models th, td',
  )
  expect(
    rule.at,
    'the base rule sets overflow-wrap: normal, so the 479px rule must come later in the sheet to win at equal specificity or lower',
  ).toBeGreaterThan(base.at)
})
