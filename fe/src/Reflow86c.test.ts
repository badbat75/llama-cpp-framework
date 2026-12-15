// Brief 86, slice 86c, defect A of the designer's review (fe/briefs/86-instance-profile-follow-ups.md):
// the unlisted alert row of the Models table (`<td colSpan={3}>` in
// InstanceProfilePage.tsx `unlistedNotice`) is the row's last cell, so
// `.instance-profile-models td:last-child` (width 1%, white-space nowrap,
// text-align end) clips the alert. The fix is one top-level rule for the
// spanning cell, placed after the td:last-child rule and at least as specific,
// that lets the alert wrap and start at the left. The file reads index.css as
// text, the way Reflow86b.test.ts does (comments dropped, the same rule regex,
// the depth from the braces before a rule); a small local copy, since importing
// a test file would register its tests here.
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

const SPANNED = '.instance-profile-models td.unlisted-cell'
// The bare spanning selector: a rule on it reaches the confirm and the
// duplicate rows too (RowDelete.tsx, ModelDuplicate.tsx), which keep td:last-child's look.
const BARE = '.instance-profile-models td[colspan]'
const BARE_SPANNED =
  /^\.instance-profile-models\s+(?:[\w.-]+\s+)*td\[colspan[^\]]*\]$/
const LAST = '.instance-profile-models td:last-child'

// The top-level rules whose selector list holds this selector.
const topWith = (sel: string): Rule[] =>
  RULES.filter(
    (r) =>
      r.depth === 0 &&
      r.flat
        .split(',')
        .map((part) => part.trim())
        .includes(sel),
  )

// The selector's weight: classes, attributes and pseudo-classes, then types.
const specificity = (sel: string): number =>
  sel.split(/\s+/).reduce((n, part) => {
    const classes = (part.match(/\.[\w-]+/g) ?? []).length
    const attrs = (part.match(/\[[^\]]*\]/g) ?? []).length
    const pseudo = (part.match(/:[a-z-]+/g) ?? []).length
    const types = (part.match(/(^|[\s>+~])[a-z][\w-]*/g) ?? []).length
    return n + classes + attrs + pseudo + types
  }, 0)

test('86c A: the spanning cell of the Models table has one top-level rule, for `.instance-profile-models td.unlisted-cell`', () => {
  expect(
    topWith(SPANNED),
    'one top-level rule for `.instance-profile-models td.unlisted-cell` (86c A: the unlisted alert row is clipped by td:last-child otherwise)',
  ).toHaveLength(1)
})

test('86c A: the spanning cell rule declares width: auto, white-space: normal and text-align: start, and nothing else', () => {
  const [rule] = topWith(SPANNED)
  expect(rule, 'the spanning cell rule exists').toBeDefined()
  const want: Array<[string, string]> = [
    ['width', 'auto'],
    ['white-space', 'normal'],
    ['text-align', 'start'],
  ]
  for (const [name, value] of want)
    expect(norm(prop(rule.body, name)), `86c A: ${name}`).toBe(value)
  expect(
    declared(rule.body),
    '86c A: exactly width, white-space and text-align, in that order',
  ).toEqual(want.map(([name]) => name))
})

test('86c A: the spanning cell rule comes after the td:last-child rule and is at least as specific', () => {
  const [spanned] = topWith(SPANNED)
  const [last] = topWith(LAST)
  expect(spanned, 'the spanning cell rule exists').toBeDefined()
  expect(last, 'the td:last-child rule exists').toBeDefined()
  expect(
    spanned.at,
    '86c A: the spanning cell rule is written after the td:last-child rule, so equal weight does not leave it behind',
  ).toBeGreaterThan(last.at)
  expect(
    specificity(SPANNED),
    '86c A: the spanning cell selector is at least as specific as td:last-child',
  ).toBeGreaterThanOrEqual(specificity(LAST))
})

test('86c scope: no rule sets width, white-space or text-align on a bare `.instance-profile-models td[colspan]`', () => {
  expect(
    BARE_SPANNED.test(BARE),
    'the matcher reads the bare selector (positive control)',
  ).toBe(true)
  expect(
    BARE_SPANNED.test(SPANNED),
    'the matcher leaves the classed selector out',
  ).toBe(false)
  const styled = RULES.filter((r) =>
    r.flat.split(',').some((part) => BARE_SPANNED.test(part.trim())),
  ).flatMap((r) =>
    declared(r.body)
      .filter((name) => ['width', 'white-space', 'text-align'].includes(name))
      .map((name) => `${r.flat}: ${name}`),
  )
  expect(
    styled,
    "86c scope: the confirm and duplicate rows keep td:last-child's width, white-space and text-align",
  ).toEqual([])
})
