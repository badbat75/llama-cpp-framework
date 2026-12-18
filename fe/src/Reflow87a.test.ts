// Brief 87, slice 87a (fe/briefs/87-instance-profile-polish.md, 87.5, 87.7 and
// 87.12), as brief 90 slice 90b amends it (90.12): the Placement column of the
// Models table of an instance profile is shown from 640 px (was 480 px), and
// below it the same text sits under the model name in the first cell
// (`span.placement-inline`). The Placement cell is the third column since 90b. The parts of the text are
// `span.placement-part`, inline-block and kept whole. jsdom applies no
// stylesheet, so the file reads index.css as text, the way Reflow86b.test.ts
// does (comments dropped, the same rule regex, the nesting depth from the
// braces before a rule, and the @media blocks by their own brace range).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { flat: string; body: string; at: number; depth: number }
type Media = { query: string; start: number; end: number }

const opened = (upto: number): number =>
  (CSS.slice(0, upto).match(/\{/g) ?? []).length -
  (CSS.slice(0, upto).match(/\}/g) ?? []).length

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  flat: m[1].trim().replace(/\s+/g, ' '),
  body: m[2],
  at: m.index ?? 0,
  depth: opened(m.index ?? 0),
}))

// Each @media block by the range its braces cover.
const MEDIA: Media[] = [...CSS.matchAll(/@media\s*([^{]+)\{/g)].map((m) => {
  const start = m.index ?? 0
  const open = start + m[0].length - 1
  let depth = 0
  let end = CSS.length
  for (let i = open; i < CSS.length; i++) {
    if (CSS[i] === '{') depth++
    else if (CSS[i] === '}') {
      depth--
      if (depth === 0) {
        end = i
        break
      }
    }
  }
  return { query: m[1].trim().replace(/\s+/g, ' '), start, end }
})

// The rules directly inside the @media block of one query.
const RULES_IN = (query: string): Rule[] =>
  RULES.filter(
    (r) =>
      r.depth === 1 &&
      MEDIA.some((m) => m.query === query && r.at > m.start && r.at < m.end),
  )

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

// The selector parts of a rule, one per comma.
const sel = (r: Rule): string[] => r.flat.split(',').map((s) => s.trim())

const MIN_640 = '(min-width: 640px)'
const MAX_639 = '(max-width: 639.98px)'
const TABLE = '.instance-profile-models'

test('87.5 (amended by 90.12 and 114 S114.3): the base rule hides the in-cell copy, no (min-width: 640px) block names it, and no rule hides the Placement column from 640 px', () => {
  const base = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes('.placement-inline'),
  )
  expect(
    base.map((r) => norm(prop(r.body, 'display'))).filter((d) => d !== ''),
    'the base rule hides .placement-inline at every width',
  ).toEqual(['none'])
  expect(
    RULES_IN(MIN_640).filter((r) => sel(r).includes('.placement-inline')),
    'no (min-width: 640px) block selects .placement-inline',
  ).toEqual([])
  const hides = RULES.filter(
    (r) =>
      sel(r).some(
        (s) =>
          s.includes(`${TABLE} `) &&
          (s.includes('nth-child(2)') || s.includes('nth-child(3)')),
      ) && norm(prop(r.body, 'display')) === 'none',
  )
  expect(
    hides.filter((r) => !RULES_IN(MAX_639).includes(r)),
    'the Model and Placement th and td are hidden only inside the max-width 639px block: none outside it (brief 87.5 as 90.12: the columns are as 86b left them from 640 px)',
  ).toEqual([])
})

test('87.5 (amended by 90.12): below 640 px the Placement th and td are display none, and the in-cell copy is a block', () => {
  const below = RULES_IN(MAX_639)
  for (const part of [`${TABLE} th:nth-child(3)`, `${TABLE} td:nth-child(3)`]) {
    const rule = below.find((r) => sel(r).includes(part))
    expect(rule, `a rule below 640 px selects ${part}`).toBeDefined()
    expect(norm(prop(rule!.body, 'display')), part).toBe('none')
  }
  const copy = below.find((r) => sel(r).includes('.placement-inline'))
  expect(copy, 'a rule below 640 px selects .placement-inline').toBeDefined()
  expect(norm(prop(copy!.body, 'display'))).toBe('block')
})

test('87.5: the media rules come after the base rules of the selectors they override (a media block above its base loses)', () => {
  const overriding = [...RULES_IN(MAX_639), ...RULES_IN(MIN_640)].filter((r) =>
    sel(r).some(
      (s) =>
        s.includes('nth-child(2)') ||
        s.includes('nth-child(3)') ||
        s === '.placement-inline',
    ),
  )
  expect(
    overriding.length,
    'the switch rules exist inside the two media blocks (brief 87.5)',
  ).toBeGreaterThan(0)
  for (const r of overriding) {
    const base = RULES.filter(
      (o) => o.depth === 0 && sel(o).some((s) => sel(r).includes(s)),
    )
    expect(
      base.every((b) => b.at < r.at),
      `${r.flat}: every top-level rule of the same selector comes before it`,
    ).toBe(true)
  }
})

test('87.7: each placement part is one inline-block, at most the cell wide, breaking anywhere when it is wider than its line', () => {
  const parts = RULES.filter((r) => sel(r).includes('.placement-part'))
  expect(parts, 'one rule selects .placement-part').toHaveLength(1)
  const body = parts[0].body
  expect(norm(prop(body, 'display'))).toBe('inline-block')
  expect(norm(prop(body, 'max-width'))).toBe('100%')
  expect(norm(prop(body, 'overflow-wrap'))).toBe('anywhere')
  expect(
    declared(body).sort(),
    'the part declares display, max-width and overflow-wrap, and nothing else (no nowrap: a long device list must wrap inside the part, not run out of the cell)',
  ).toEqual(['display', 'max-width', 'overflow-wrap'])
})

test('87.7: the in-cell copy is muted and sets no font size of its own (the cell font)', () => {
  const copies = RULES.filter((r) => sel(r).includes('.placement-inline'))
  expect(copies.length, 'a rule selects .placement-inline').toBeGreaterThan(0)
  expect(
    copies.some((r) => norm(prop(r.body, 'color')) === 'var(--muted)'),
    'a .placement-inline rule sets color: var(--muted)',
  ).toBe(true)
  expect(
    copies.flatMap((r) => declared(r.body)),
    '.placement-inline takes the font size of the cell',
  ).not.toContain('font-size')
})

test('87.12: the Actions cell keeps its nowrap and 1% width (the last-child rule of the table is unchanged)', () => {
  const last = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes(`${TABLE} td:last-child`),
  )
  expect(
    last,
    'one top-level rule selects the last cell of the Models table',
  ).toHaveLength(1)
  expect(norm(prop(last[0].body, 'width'))).toBe('1%')
  expect(norm(prop(last[0].body, 'white-space'))).toBe('nowrap')
  expect(norm(prop(last[0].body, 'text-align'))).toBe('end')
})
