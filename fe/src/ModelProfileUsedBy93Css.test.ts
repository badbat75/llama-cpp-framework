// Brief 93, slice 93 (fe/briefs/93-model-profile-used-by.md, 93.6 and 93.10):
// the Used by table of the model page folds at 640 px like the Models table of
// 90.12. Below 640 px the Instance profile column is hidden and the first cell
// shows `.used-by-inline` ("Instance profile: {link}"); from 640 px the line is
// hidden and both columns show. jsdom applies no stylesheet, so the file reads
// index.css as text, the way InstanceProfileTable90bCss.test.ts does. The wrap
// at 320 px, the 200 % text and the contrast are the UX check's (93.7).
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

const MAX_FOLD = '(max-width: 639.98px)'
const MIN_640 = '(min-width: 640px)'
const TABLE = '.used-by'
const INLINE = '.used-by-inline'

test('93.6 (as 90.12): the fold narrow block is exactly (max-width: 639.98px); no (max-width: 639px) block holds the Used by rules', () => {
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
          sel(r).some((s) => s.includes(TABLE)),
      ),
  )
  expect(stale, 'no 639px block holds the fold rules').toEqual([])
})

test('93.6: below 640 px the Instance profile th and td are display none, and the Configuration column stays', () => {
  const below = RULES_IN(MAX_FOLD)
  for (const part of [`${TABLE} th:nth-child(2)`, `${TABLE} td:nth-child(2)`]) {
    const rule = below.find((r) => sel(r).includes(part))
    expect(rule, `a rule below 640 px selects ${part}`).toBeDefined()
    expect(norm(prop(rule!.body, 'display')), part).toBe('none')
  }
  const first = below.filter((r) =>
    sel(r).some(
      (s) => s.includes(':nth-child(1)') || s.includes(':first-child'),
    ),
  )
  expect(
    first.map((r) => norm(prop(r.body, 'display'))).filter((d) => d === 'none'),
    'no rule below 640 px hides the Configuration column',
  ).toEqual([])
})

test('93.6: from 640 px no rule hides the Instance profile column; the hiding sits in the max-width block only', () => {
  const hides = RULES.filter(
    (r) =>
      sel(r).some(
        (s) => s.includes(`${TABLE} `) && s.includes('nth-child(2)'),
      ) && norm(prop(r.body, 'display')) === 'none',
  )
  expect(
    hides.filter((r) => !RULES_IN(MAX_FOLD).includes(r)),
    'the Instance profile cells are hidden only inside the max-width 639.98px block',
  ).toEqual([])
})

test('93.6 (reviewer): the Instance profile line is hidden by its base rule, and shown only inside (max-width: 639.98px)', () => {
  const below = RULES_IN(MAX_FOLD).find((r) => sel(r).includes(INLINE))
  expect(below, 'a rule below 640 px selects .used-by-inline').toBeDefined()
  expect(norm(prop(below!.body, 'display'))).toBe('block')
  const base = RULES.filter((r) => r.depth === 0 && sel(r).includes(INLINE))
  expect(
    base.map((r) => norm(prop(r.body, 'display'))),
    'the base rule hides the line from every width',
  ).toEqual(['none'])
})

test('93.6 (reviewer): no (min-width: 640px) block touches the Instance profile line, so 639.98 and 640 px leave no sub-pixel gap', () => {
  expect(
    RULES_IN(MIN_640)
      .filter((r) => sel(r).some((s) => s.includes(INLINE)))
      .map((r) => r.flat),
    'no (min-width: 640px) block selects the line: 639.98 and 640 px leave no width showing both columns and the line',
  ).toEqual([])
})

test('93.6: the fold rules come after every base rule of the table (same specificity, the later one wins)', () => {
  const fold = MEDIA.find((m) => m.query === MAX_FOLD)
  expect(fold, 'the fold block exists').toBeDefined()
  const base = RULES.filter(
    (r) => r.depth === 0 && sel(r).some((s) => s.includes(TABLE)),
  )
  expect(
    base.filter((r) => r.at > fold!.start).map((r) => r.flat),
    'no top-level Used by rule comes after the fold block',
  ).toEqual([])
})

test('93.6: the table cells and the line take overflow-wrap anywhere, so a long name cannot widen the table', () => {
  const cells = RULES.filter((r) =>
    sel(r).some((s) => s.includes(`${TABLE} td`)),
  )
  expect(
    cells.some((r) => norm(prop(r.body, 'overflow-wrap')) === 'anywhere'),
    'a rule sets overflow-wrap: anywhere on the table cells',
  ).toBe(true)
  const line = RULES.filter((r) => sel(r).includes(INLINE))
  expect(
    line.some((r) => norm(prop(r.body, 'overflow-wrap')) === 'anywhere'),
    'a rule sets overflow-wrap: anywhere on .used-by-inline',
  ).toBe(true)
})

test('93.10: no rule takes the underline off a link of the table (the link is not colour alone, 1.4.1)', () => {
  const none = RULES.filter(
    (r) =>
      sel(r).some((s) => s.includes(TABLE) && /\ba\b/.test(s)) &&
      /text-decoration\s*:\s*none/.test(r.body),
  )
  expect(
    none.map((r) => r.flat),
    'no text-decoration none on a table link',
  ).toEqual([])
})

test('93.5 and 93.10: no rule removes the focus ring of a table link (outline none or 0)', () => {
  const bare = RULES.filter(
    (r) =>
      sel(r).some((s) => s.includes(TABLE)) &&
      /outline\s*:\s*(none|0)\b/.test(r.body),
  )
  expect(
    bare.map((r) => r.flat),
    'no outline none on the table',
  ).toEqual([])
})

test('93.10: a rule gives the table links a height of 24 px or more (2.5.8), as the instance profile table’s links', () => {
  const tall = RULES.filter(
    (r) =>
      sel(r).some((s) => s.includes(TABLE) && /\ba\b/.test(s)) &&
      [prop(r.body, 'min-height'), prop(r.body, 'height')].some((v) => {
        const px = /^(\d+(?:\.\d+)?)px$/.exec(norm(v))
        return px !== null && Number(px[1]) >= 24
      }),
  )
  expect(
    tall.length,
    'one rule sets min-height (or height) of at least 24px on a table link',
  ).toBeGreaterThan(0)
})

test('114 S114.4: table.used-by has margin-bottom var(--space-5) and max-width 42rem', () => {
  const base = RULES.filter(
    (r) =>
      r.depth === 0 && sel(r).some((s) => s === 'table.used-by' || s === TABLE),
  )
  const decl = (name: string) =>
    base.map((r) => norm(prop(r.body, name))).filter((v) => v !== '')
  expect(decl('margin-bottom')).toContain('var(--space-5)')
  expect(decl('max-width')).toContain('42rem')
})
