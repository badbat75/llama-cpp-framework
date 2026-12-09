// Brief 53, the stylesheet text (fe/briefs/53-clash-line-and-start-from.md):
// 53.5 (the create form's choices stack by `.radio-list > label`, and the rule
// that matched nothing is gone) and 53.6 (the legend's line from 45em takes
// the radio row's padding on `.radio-list`, as DL1.5 gives a picker's). jsdom
// applies no sheet, so the rules are read as text, as DesignLeftovers39 reads
// them. The boxes themselves are the UX check's `start-from-stack` probe.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { sel: string; body: string; media: string }

/** Every style rule, top level or one at-rule deep, with its at-rule prelude. */
function rules(): Rule[] {
  const out: Rule[] = []
  let i = 0
  while (i < CSS.length) {
    const open = CSS.indexOf('{', i)
    if (open < 0) break
    const head = CSS.slice(i, open).trim().replace(/\s+/g, ' ')
    if (head.startsWith('@')) {
      let depth = 1
      let j = open + 1
      while (j < CSS.length && depth > 0) {
        if (CSS[j] === '{') depth++
        else if (CSS[j] === '}') depth--
        j++
      }
      const inner = CSS.slice(open + 1, j - 1)
      for (const m of inner.matchAll(/([^{}]+)\{([^{}]*)\}/g))
        out.push({
          sel: m[1]!.trim().replace(/\s+/g, ' '),
          body: m[2]!,
          media: head,
        })
      i = j
    } else {
      const close = CSS.indexOf('}', open)
      out.push({ sel: head, body: CSS.slice(open + 1, close), media: '' })
      i = close + 1
    }
  }
  return out
}

const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const k = d.indexOf(':')
    if (k >= 0 && d.slice(0, k).trim() === name)
      val = d
        .slice(k + 1)
        .trim()
        .replace(/\s+/g, ' ')
  }
  return val
}

const parts = (r: Rule) => r.sel.split(',').map((p) => p.trim())
const compact = (v: string) => v.replace(/\s+/g, '')

test('53.5: the stacking rule of the draft picker (it matched nothing since brief 49) is gone', () => {
  const hits = rules().filter((r) =>
    parts(r).some((p) => p.includes(':has(> label:nth-child(3))')),
  )
  expect(
    hits.map((r) => r.sel),
    'no rule holds the :has(> label:nth-child(3)) selector',
  ).toEqual([])
})

test('53.5: a .radio-list > label rule takes the full line: flex-basis 100%', () => {
  const hits = rules().filter(
    (r) =>
      r.media === '' &&
      parts(r).some((p) => compact(p) === '.radio-list>label') &&
      prop(r.body, 'flex-basis') === '100%',
  )
  expect(
    hits.map((r) => r.sel),
    'a top-level .radio-list > label rule with flex-basis: 100%',
  ).not.toEqual([])
})

test('53.6: from 45em, the radio row of .radio-list takes the picker radio row padding, (--control-h minus one body line) / 2', () => {
  const want = compact(
    'calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)',
  )
  const hits = rules().filter(
    (r) =>
      /min-width:\s*45em/.test(r.media) &&
      parts(r).some((p) => /\.radio-list\b/.test(p)) &&
      (compact(prop(r.body, 'padding-block')) === want ||
        (compact(prop(r.body, 'padding-top')) === want &&
          compact(prop(r.body, 'padding-bottom')) === want)),
  )
  expect(
    hits.map((r) => r.sel),
    'a 45em rule reaching .radio-list with that padding',
  ).not.toEqual([])
})

test('53.1: the clash line keeps its colour, --muted, now it drops field-hint: a .field-elsewhere rule sets color: var(--muted)', () => {
  const hits = rules().filter(
    (r) =>
      r.media === '' &&
      parts(r).some((p) => compact(p) === '.field-elsewhere') &&
      prop(r.body, 'color') === 'var(--muted)',
  )
  expect(
    hits.map((r) => r.sel),
    'a top-level .field-elsewhere rule with color: var(--muted)',
  ).not.toEqual([])
})

// 53.2 (the designer's measured fix, fe/briefs/53-clash-line-and-start-from.md
// section 3): the 8 px under Use this value goes to a button that has a visible
// box after it, not to `:not(:last-child)`, which the hidden span of a control
// (`.visually-hidden`) matched. Selectors are compared whole: they hold commas.
const SPACE_UNDER_USE =
  '.field-elsewhere-use:has(~ :not(.visually-hidden, [hidden], :empty))'
const SPACE_UNDER_USE_BARE =
  ':not(.field) > .field-elsewhere-use:has(~ :not(.visually-hidden, [hidden], :empty))'

const ofSel = (sel: string) =>
  rules().filter((r) => r.media === '' && compact(r.sel) === compact(sel))

test('53.2: a button with a visible box after it takes margin-bottom: var(--space-1) (the picker gap of 8 px)', () => {
  expect(
    ofSel(SPACE_UNDER_USE).map((r) => prop(r.body, 'margin-bottom')),
    `a top-level rule for ${SPACE_UNDER_USE} with margin-bottom: var(--space-1)`,
  ).toContain('var(--space-1)')
})

test('53.2: a button outside .field with a visible box after it takes margin-bottom: var(--space-2) (the GPUs gap of 8 px)', () => {
  expect(
    ofSel(SPACE_UNDER_USE_BARE).map((r) => prop(r.body, 'margin-bottom')),
    `a top-level rule for ${SPACE_UNDER_USE_BARE} with margin-bottom: var(--space-2)`,
  ).toContain('var(--space-2)')
})

test('53.2: no .field-elsewhere-use:not(:last-child) rule is left (the hidden span of a control matched it)', () => {
  const old = rules().filter((r) =>
    parts(r).some((p) =>
      compact(p).includes('.field-elsewhere-use:not(:last-child)'),
    ),
  )
  expect(
    old.map((r) => r.sel),
    'no .field-elsewhere-use:not(:last-child) rule is left',
  ).toEqual([])
})
