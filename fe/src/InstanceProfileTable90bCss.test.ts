// Brief 90, slice 90b (fe/briefs/90-instance-page-and-configurations.md, 90.12
// and 90.15): the Models table's fold moves from 480 px to 640 px (amends brief
// 87.5). Below 640 px the Model and Placement cells are hidden and the first
// cell shows `.model-inline` ("Model: {link}") and `.placement-inline`; from
// 640 px the in-cell lines are hidden and both columns show. jsdom applies no
// stylesheet, so the file reads index.css as text, the way Reflow87a.test.ts
// does (comments dropped, the same rule regex, the @media blocks by their own
// brace range). The wrap at 320 px and the fold's geometry are the UX check's.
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

const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

// The selector parts of a rule, one per comma.
const sel = (r: Rule): string[] => r.flat.split(',').map((s) => s.trim())

// The narrow block ends at 639.98 px, not 639 px, so 639.5 px is in one block
// and no width falls between the fold's two queries (the project's other folds
// use .98, e.g. 479.98 px).
const MAX_FOLD = '(max-width: 639.98px)'
const MIN_640 = '(min-width: 640px)'
const MAX_479 = '(max-width: 479px)'
const TABLE = '.instance-profile-models'

test('90.12 (review D2): the fold narrow block is exactly (max-width: 639.98px); no (max-width: 639px) block holds the fold rules', () => {
  expect(
    MEDIA.some((m) => m.query === MAX_FOLD),
    'a block with the query (max-width: 639.98px) exists',
  ).toBe(true)
  const stale = MEDIA.filter(
    (m) =>
      m.query === '(max-width: 639px)' &&
      RULES.some(
        (r) =>
          r.at > m.start &&
          r.at < m.end &&
          sel(r).some(
            (s) =>
              s.includes(TABLE) ||
              s.includes('model-inline') ||
              s.includes('placement-inline'),
          ),
      ),
  )
  expect(stale, 'no 639px block holds the fold rules').toEqual([])
})

test('90.12: below 640 px the Model line shows, as a block in the first cell; from 640 px it is hidden', () => {
  const below = RULES_IN(MAX_FOLD).find((r) => sel(r).includes('.model-inline'))
  expect(below, 'a rule below 640 px selects .model-inline').toBeDefined()
  expect(norm(prop(below!.body, 'display'))).toBe('block')
  // 114 S114.3: the base rule hides the line, so exactly one of the two shows at every width.
  const base = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes('.model-inline'),
  )
  expect(
    base.map((r) => norm(prop(r.body, 'display'))).filter((d) => d !== ''),
    'the base rule hides .model-inline (114 S114.3)',
  ).toEqual(['none'])
  expect(
    RULES_IN(MIN_640).filter((r) =>
      sel(r).some((s) => s.includes('.model-inline')),
    ),
    'no (min-width: 640px) block names .model-inline',
  ).toEqual([])
})

test('90.12: below 640 px the Model and Placement th and td are display none, the Configuration column stays', () => {
  const below = RULES_IN(MAX_FOLD)
  for (const col of [2, 3]) {
    for (const part of [
      `${TABLE} th:nth-child(${col})`,
      `${TABLE} td:nth-child(${col})`,
    ]) {
      const rule = below.find((r) => sel(r).includes(part))
      expect(rule, `a rule below 640 px selects ${part}`).toBeDefined()
      expect(norm(prop(rule!.body, 'display')), part).toBe('none')
    }
  }
  const first = below.filter((r) =>
    sel(r).some(
      (s) => s.includes(':nth-child(1)') || s.includes(':first-child'),
    ),
  )
  expect(
    first.map((r) => norm(prop(r.body, 'display'))).filter((d) => d === 'none'),
    'no rule below 640 px hides the first column',
  ).toEqual([])
})

test('90.12: from 640 px no rule hides the Model or the Placement column (the hiding sits in the max-width 639px block only)', () => {
  const hides = RULES.filter(
    (r) =>
      sel(r).some(
        (s) =>
          s.includes(`${TABLE} `) &&
          (s.includes('nth-child(2)') || s.includes('nth-child(3)')),
      ) && norm(prop(r.body, 'display')) === 'none',
  )
  expect(
    hides.filter((r) => !RULES_IN(MAX_FOLD).includes(r)),
    'the Model and Placement cells are hidden only inside the max-width 639px block',
  ).toEqual([])
})

test('90.12: the in-cell placement copy is shown below 640 px and hidden from it, the fold is one fold at 640 px', () => {
  const below = RULES_IN(MAX_FOLD).find((r) =>
    sel(r).includes('.placement-inline'),
  )
  expect(below, 'a rule below 640 px selects .placement-inline').toBeDefined()
  expect(norm(prop(below!.body, 'display'))).toBe('block')
  // 114 S114.3: the base rule hides the line; no (min-width: 640px) block names it.
  const base = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes('.placement-inline'),
  )
  expect(
    base.map((r) => norm(prop(r.body, 'display'))).filter((d) => d !== ''),
    'the base rule hides .placement-inline (114 S114.3)',
  ).toEqual(['none'])
  expect(
    RULES_IN(MIN_640).filter((r) =>
      sel(r).some((s) => s.includes('.placement-inline')),
    ),
    'no (min-width: 640px) block names .placement-inline',
  ).toEqual([])
})

test('90.12: no rule of the Models table or its in-cell lines names 480 px any more (the fold moved to 640 px)', () => {
  const at480 = [
    ...RULES_IN('(min-width: 480px)'),
    ...RULES_IN(MAX_479),
  ].filter((r) =>
    sel(r).some(
      (s) =>
        s.includes(TABLE) ||
        s.includes('placement-inline') ||
        s.includes('model-inline'),
    ),
  )
  expect(at480.map((r) => r.flat)).toEqual([
    // The first column's anywhere below 480 px (85.12) is not part of the fold.
    `${TABLE} th:first-child, ${TABLE} td:first-child`,
    // The stacked row buttons below 480 px (115 CT115.1) are not part of the fold.
    `${TABLE} td:last-child > button.ot-another`,
  ])
})

test('90.12: the Model cell and the Model line take overflow-wrap anywhere, like the Placement cell', () => {
  const cell = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes(`${TABLE} td:nth-child(2)`),
  )
  expect(cell, 'one top-level rule selects the Model cell').toHaveLength(1)
  expect(norm(prop(cell[0].body, 'overflow-wrap'))).toBe('anywhere')
  const line = RULES.filter((r) => sel(r).includes('.model-inline'))
  expect(
    line.some((r) => norm(prop(r.body, 'overflow-wrap')) === 'anywhere'),
    'a rule sets overflow-wrap: anywhere on .model-inline',
  ).toBe(true)
})

test('90.12: the Placement cell is the third column, and the last column keeps its nowrap and 1% width', () => {
  const placement = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes(`${TABLE} td:nth-child(3)`),
  )
  expect(
    placement.some((r) => norm(prop(r.body, 'overflow-wrap')) === 'anywhere'),
    'the Placement cell wraps anywhere',
  ).toBe(true)
  const last = RULES.filter(
    (r) => r.depth === 0 && sel(r).includes(`${TABLE} td:last-child`),
  )
  expect(last, 'one top-level rule selects the last cell').toHaveLength(1)
  expect(norm(prop(last[0].body, 'width'))).toBe('1%')
  expect(norm(prop(last[0].body, 'white-space'))).toBe('nowrap')
})

test('90.12: the muted Shadow of line is gone from index.css (its rule is removed with the line)', () => {
  expect(
    RULES.filter((r) => sel(r).some((s) => s.includes('.shadow-of'))),
    'no rule selects .shadow-of',
  ).toEqual([])
})

test('90.15: the link in the Model line is not muted: no rule gives an a inside .model-inline the muted colour', () => {
  const muted = RULES.filter(
    (r) =>
      norm(prop(r.body, 'color')) === 'var(--muted)' &&
      sel(r).some((s) => s.includes('model-inline') && /\ba\b/.test(s)),
  )
  expect(muted, 'no muted colour on the link of the Model line').toEqual([])
})

test('90.15: the Model line is muted (the lead is muted, the link keeps the accent)', () => {
  const copies = RULES.filter((r) => sel(r).includes('.model-inline'))
  expect(
    copies.some((r) => norm(prop(r.body, 'color')) === 'var(--muted)'),
    '.model-inline sets color: var(--muted)',
  ).toBe(true)
})
