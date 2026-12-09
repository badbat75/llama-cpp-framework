// Brief 54, the stylesheet text (fe/briefs/54-clash-margins-and-start-from-padding.md):
// 54.4 (the clash line's margins, one rule per context, decision 1) and 54.6
// (the Start from's padding at the top only, from 45em). jsdom applies no sheet
// and no margins, so the rules are read as text, as ClashStart53Css reads them.
// The boxes themselves are the UX check's `clash-geometry` and `start-from-stack`
// probes. Selectors are compared whole: they hold commas and combinators.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { sel: string; body: string; media: string }

/** Every style rule, top level or one at-rule deep, in sheet order, with its at-rule prelude. */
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

const compact = (v: string) => v.replace(/\s+/g, '')

/** The top-level rules whose whole selector is `sel`, in sheet order. */
const topLevel = (sel: string) =>
  rules().filter((r) => r.media === '' && compact(r.sel) === compact(sel))

const CLASH_BASE = '.field-elsewhere'
const CLASH_NOT_FIELD = ':not(.field)>.field-elsewhere'
const CLASH_AFTER_FIELD_P = '.field>p+.field-elsewhere'
const CLASH_RADIO_ROW = '.field-control>.field-elsewhere'
const START_FROM_PAD =
  'calc((var(--control-h) - var(--lh) * var(--fs-body)) / 2)'

test('54.4: the clash line has margin var(--space-1) 0 (8 px above after a control in a field grid, 16 px after a text line)', () => {
  expect(
    topLevel(CLASH_BASE).map((r) => compact(prop(r.body, 'margin'))),
    `a top-level ${CLASH_BASE} rule with margin: var(--space-1) 0`,
  ).toContain(compact('var(--space-1) 0'))
})

test('54.4: a clash line outside a field takes margin-bottom var(--space-2) (8 px down to its button in a plain block)', () => {
  expect(
    topLevel(CLASH_NOT_FIELD).map((r) => prop(r.body, 'margin-bottom')),
    `a top-level ${CLASH_NOT_FIELD} rule with margin-bottom: var(--space-2)`,
  ).toContain('var(--space-2)')
})

test('54.4: a clash line after a paragraph in a field takes margin-top 0 (the paragraph rhythm of 16 px stays)', () => {
  expect(
    topLevel(CLASH_AFTER_FIELD_P).map((r) => prop(r.body, 'margin-top')),
    `a top-level ${CLASH_AFTER_FIELD_P} rule with margin-top: 0`,
  ).toContain('0')
})

test('54.4: in a radio row the clash line takes the whole row (flex-basis 100%) and no bottom margin', () => {
  const hits = topLevel(CLASH_RADIO_ROW).filter(
    (r) =>
      prop(r.body, 'flex-basis') === '100%' &&
      prop(r.body, 'margin-bottom') === '0',
  )
  expect(
    hits.map((r) => r.sel),
    `a top-level ${CLASH_RADIO_ROW} rule with flex-basis: 100% and margin-bottom: 0`,
  ).not.toEqual([])
})

test('54.4: the radio row rule comes after the :not(.field) rule, so it wins at equal specificity', () => {
  const all = rules()
  const notField = all.findIndex(
    (r) => r.media === '' && compact(r.sel) === CLASH_NOT_FIELD,
  )
  const radioRow = all.findIndex(
    (r) =>
      r.media === '' &&
      compact(r.sel) === CLASH_RADIO_ROW &&
      prop(r.body, 'flex-basis') === '100%',
  )
  expect(
    notField,
    `a top-level ${CLASH_NOT_FIELD} rule`,
  ).toBeGreaterThanOrEqual(0)
  expect(
    radioRow,
    `a top-level ${CLASH_RADIO_ROW} rule`,
  ).toBeGreaterThanOrEqual(0)
  expect(
    radioRow,
    'the radio row rule sits after the :not(.field) rule',
  ).toBeGreaterThan(notField)
})

test('54.6: from 45em .radio-list is padded at the top only: padding-block (--control-h minus one body line) / 2, then 0', () => {
  const hits = rules().filter(
    (r) =>
      /min-width:\s*45em/.test(r.media) &&
      compact(r.sel) === '.radio-list' &&
      compact(prop(r.body, 'padding-block')) === compact(`${START_FROM_PAD} 0`),
  )
  expect(
    hits.map((r) => r.sel),
    `a 45em ${'.radio-list'} rule with padding-block: ${START_FROM_PAD} 0`,
  ).not.toEqual([])
})

test('54.6: no .radio-list rule keeps the old padding on both block sides (the 30.8 px below the last Start from choice)', () => {
  const both = rules().filter(
    (r) =>
      compact(r.sel) === '.radio-list' &&
      compact(prop(r.body, 'padding-block')) === compact(START_FROM_PAD),
  )
  expect(
    both.map((r) => `${r.media} ${r.sel}`),
    'no .radio-list rule with padding-block of the half line on both sides',
  ).toEqual([])
})
