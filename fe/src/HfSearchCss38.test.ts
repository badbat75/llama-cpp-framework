// Brief 38, slice 38S, the designer's review (38 S.12 amended, 38 S.13): the
// Search dialog's result rows and the shared wide dialog's small-screen rules,
// read as stylesheet text (jsdom draws no boxes; the measured half is the UX
// check's `model-search-*` probes). The reader is a small local copy of
// BrowseCss38.test.ts's (a test file exports no helper).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const depth = (upto: number): number =>
  (CSS.slice(0, upto).match(/\{/g) ?? []).length -
  (CSS.slice(0, upto).match(/\}/g) ?? []).length

const TOP = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)]
  .map((m) => ({
    sel: m[1]!.trim().replace(/\s+/g, ' '),
    body: m[2]!,
    depth: depth(m.index ?? 0),
  }))
  .filter((r) => r.depth === 0)

const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name)
      val = d
        .slice(i + 1)
        .trim()
        .replace(/\s+/g, ' ')
  }
  return val
}

/** The one top-level rule with exactly this selector (a selector list is one
 * rule, so name the list whole). */
function rule(sel: string) {
  const found = TOP.filter((r) => r.sel === sel)
  expect(found, `one top-level rule ${sel}`).toHaveLength(1)
  return found[0]!
}

test('38 S.12: .dialog-wide ul is a flex column of rows --space-2 apart (the rows are no pills, so no extra margin)', () => {
  const r = rule('.dialog-wide ul')
  expect(prop(r.body, 'display')).toBe('flex')
  expect(prop(r.body, 'flex-direction')).toBe('column')
  expect(prop(r.body, 'gap')).toBe('var(--space-2)')
})

test('38 S.12: a row that leads on aligns to the first line, --space-3 from its chevron, with --radius-card corners', () => {
  const r = rule('.dialog-wide ul button:has(> .icon)')
  expect(prop(r.body, 'align-items')).toBe('flex-start')
  expect(prop(r.body, 'gap')).toBe('var(--space-3)')
  expect(prop(r.body, 'border-radius')).toBe('var(--radius-card)')
})

test("38 S.12: the chevron's margin-top centres the 1.25em icon on the first line: calc((var(--lh) * 1em - 1.25em) / 2)", () => {
  const r = rule('.dialog-wide ul button > .icon')
  expect(prop(r.body, 'margin-top')).toBe(
    'calc((var(--lh) * 1em - 1.25em) / 2)',
  )
})

test('38 S.12: the row text span shrinks (min-width 0) and breaks an id with no break point (overflow-wrap anywhere)', () => {
  const r = rule('.dialog-wide ul button > span')
  expect(prop(r.body, 'min-width')).toBe('0')
  expect(prop(r.body, 'overflow-wrap')).toBe('anywhere')
})

test("38 S.13: the wide dialog's search input and select shrink (min-width 0)", () => {
  expect(
    prop(rule(".dialog-wide input[type='search']").body, 'min-width'),
  ).toBe('0')
  const sel = TOP.filter(
    (r) => /\.dialog-wide/.test(r.sel) && /\bselect\b/.test(r.sel),
  )
  expect(
    sel.map((r) => prop(r.body, 'min-width')),
    'a .dialog-wide select rule with min-width 0',
  ).toContain('0')
})

test('38 S.13: .browse-list keeps at least min(12rem, 40dvh) so the list is never squeezed away at 200 % text', () => {
  expect(prop(rule('.browse-list').body, 'min-height')).toBe(
    'min(12rem, 40dvh)',
  )
})

test('38 S.13: the step 1 control boxes shrink (.dialog-wide .field-control > div has min-width 0) and their input and select fill the box (width 100%)', () => {
  expect(
    prop(rule('.dialog-wide .field-control > div').body, 'min-width'),
  ).toBe('0')
  expect(
    prop(
      rule(
        '.dialog-wide .field-control > div > input, .dialog-wide .field-control > div > select',
      ).body,
      'width',
    ),
  ).toBe('100%')
})

test('38 S.12 (section 2): the opener row box has column-gap var(--space-2)', () => {
  expect(
    prop(
      rule('.field > div > .field-control:has(> button)').body,
      'column-gap',
    ),
  ).toBe('var(--space-2)')
})
