// Brief 86, slice 86c, defect A of the designer's review (fe/briefs/86-instance-profile-follow-ups.md):
// the spanning cell rule of the Models table was retired by brief 88 (slice 88b),
// with its three tests. The scope test stays: no rule styles a bare
// `td[colspan]` of the Models table. The file reads index.css as text, the way
// Reflow86b.test.ts does (comments dropped, the same rule regex, the depth from
// the braces before a rule); a small local copy, since importing a test file would
// register its tests here.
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

const declared = (body: string): string[] =>
  body
    .split(';')
    .map((d) => d.slice(0, d.indexOf(':')).trim())
    .filter((name) => name !== '' && !name.startsWith('--'))

const SPANNED = '.instance-profile-models td.unlisted-cell'
// The bare spanning selector: a rule on it reaches the confirm and the
// add-another rows too (RowDelete.tsx, ShadowAnother.tsx), which keep td:last-child's look.
const BARE = '.instance-profile-models td[colspan]'
const BARE_SPANNED =
  /^\.instance-profile-models\s+(?:[\w.-]+\s+)*td\[colspan[^\]]*\]$/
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
