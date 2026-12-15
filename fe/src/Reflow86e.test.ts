// Brief 86, slice 86e (the designer's review of the "Copy settings from another
// entry" button, fe/src/InstanceProfileModelEntry.tsx CopyControl): the button is
// a `button.secondary` with the copy icon inside it, and its icon sat flush
// against the label. The icon-to-text gap is given only to the buttons the three
// rules of index.css select (`.dialog-wide button:has(> .icon)`,
// `.field-control > button:has(> .icon)`, `.save-actions > button:has(> .icon)`).
// The fix is a class on the button, `icon-button-gap`, whose top-level rule
// declares the same three declarations as those rules. The file reads index.css
// as text, the way Reflow86b.test.ts does (comments dropped, the same rule regex,
// the depth from the braces before a rule).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { compact: string; flat: string; body: string; depth: number }

const opened = (upto: number): number =>
  (CSS.slice(0, upto).match(/\{/g) ?? []).length -
  (CSS.slice(0, upto).match(/\}/g) ?? []).length

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  compact: m[1]!.replace(/\s+/g, ''),
  flat: m[1]!.trim().replace(/\s+/g, ' '),
  body: m[2]!,
  depth: opened(m.index ?? 0),
}))

const TOP = RULES.filter((r) => r.depth === 0)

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

const ICON_GAP = ['align-items', 'display', 'gap']
const REFERENCE = '.field-control > button:has(> .icon)'

// The one top-level rule of the class the copy button carries.
function classRule(): Rule {
  const list = TOP.filter((r) => r.compact === '.icon-button-gap')
  expect(
    list.length,
    'one top-level rule for .icon-button-gap (86e: the copy button holds its icon beside its words at the gap of the other icon buttons; the class is the one the designer review names)',
  ).toBe(1)
  return list[0]!
}

test('86e designer review: .icon-button-gap is one top-level rule that declares display, align-items and gap and nothing else', () => {
  const rule = classRule()
  expect(
    declared(rule.body).sort(),
    'the icon rules of index.css declare these three, and the class declares the same three: display inline-flex so gap applies, align-items centre so the icon sits on the words, gap the icon-to-text space',
  ).toEqual(ICON_GAP)
})

test('86e designer review: .icon-button-gap gives the same values as the icon rules: .field-control > button:has(> .icon) keeps display, align-items and gap', () => {
  const reference = RULES.filter((r) =>
    r.flat
      .split(',')
      .map((p) => p.trim())
      .includes(REFERENCE),
  )
  expect(
    reference.length,
    `the icon rule ${REFERENCE} exists, as the one rule of the three selectors`,
  ).toBe(1)
  const rule = classRule()
  for (const name of ICON_GAP)
    expect(
      norm(prop(rule.body, name)),
      `${name}: the same value as the icon rule of ${REFERENCE}`,
    ).toBe(norm(prop(reference[0]!.body, name)))
})

test('86e designer review: no rule that reaches a .secondary button sets display, align-items or gap, so the icon-button-gap values are the ones the copy button takes', () => {
  // The copy button is button.secondary. A rule of the sheet that names
  // .secondary and sets one of the three would win over the class (or come
  // later with the same weight) and undo the gap. Day-one green guard: nothing
  // sets them today.
  expect(
    TOP.filter(
      (r) =>
        /\.secondary\b/.test(r.flat) &&
        ICON_GAP.some((name) => prop(r.body, name) !== ''),
    ).map((r) => r.flat),
    'no top-level rule that names .secondary sets display, align-items or gap',
  ).toEqual([])
})
