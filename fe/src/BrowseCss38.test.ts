// Brief 38, slice 38B, the designer's review (B.12a, B.12b, B.12d, B.12e): the
// Browse dialog's layout, read as stylesheet text (jsdom draws no boxes; the
// measured half is the UX check's `model-browse-many`). The reader is a small
// local copy of the other CSS pins' (a test file exports no helper).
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

test('38 B.12a: .browse-list is the list box: flex 1 1 auto, min-height 0, overflow-y auto, scroll-padding-block-end --space-5, a 1px --line border above and below and --space-3 before the status line', () => {
  const r = rule('.browse-list')
  expect(prop(r.body, 'flex')).toBe('1 1 auto')
  // 38 S.13 (38S review) raises the floor from 0 so the list survives 200 % text.
  expect(prop(r.body, 'min-height')).toBe('min(12rem, 40dvh)')
  expect(prop(r.body, 'overflow-y')).toBe('auto')
  expect(prop(r.body, 'scroll-padding-block-end')).toBe('var(--space-5)')
  const line = '1px solid var(--line)'
  const both =
    prop(r.body, 'border-block') === line ||
    (prop(r.body, 'border-top') === line &&
      prop(r.body, 'border-bottom') === line)
  expect(both, 'a --line border top and bottom').toBe(true)
  expect(
    [prop(r.body, 'margin-bottom'), prop(r.body, 'margin-block-end')],
    'the space before the status line is the box margin',
  ).toContain('var(--space-3)')
})

test('38 B.12a: no fieldset of the wide dialog scrolls: the overflow is the box around the outer fieldset', () => {
  const sets = TOP.filter(
    (r) => r.sel.includes('.dialog-wide') && /fieldset$/.test(r.sel),
  )
  expect(sets.length, 'the sheet styles the dialog fieldsets').toBeGreaterThan(
    0,
  )
  for (const r of sets) {
    expect(
      [
        prop(r.body, 'overflow'),
        prop(r.body, 'overflow-y'),
        prop(r.body, 'flex'),
      ],
      r.sel,
    ).toEqual(['', '', ''])
  }
})

test('38 B.12b: .dialog-wide[open] is the flex column, no rule of .dialog-wide alone sets display, its h2 is flex none and its form flex 1 1 auto with min-height 0 and no max-height or overflow', () => {
  const open = rule('.dialog-wide[open]')
  expect(prop(open.body, 'display')).toBe('flex')
  expect(prop(open.body, 'flex-direction')).toBe('column')
  expect(
    prop(rule('.dialog-wide').body, 'display'),
    'display on the closed dialog would show it',
  ).toBe('')
  const h2 = TOP.filter((r) =>
    ['.dialog-wide h2', '.dialog-wide > h2'].includes(r.sel),
  )
  expect(h2.map((r) => prop(r.body, 'flex'))).toEqual(['none'])
  const form = rule('.dialog-wide form')
  expect(prop(form.body, 'flex')).toBe('1 1 auto')
  expect(prop(form.body, 'min-height')).toBe('0')
  expect(prop(form.body, 'max-height')).toBe('')
  expect(prop(form.body, 'overflow')).toBe('')
  expect(prop(form.body, 'overflow-y')).toBe('')
  expect(CSS, 'no hand-measured heading height').not.toContain('3.5rem')
})

test("38 B.12d: .dialog-wide input[type='search'] has the text-input look, scoped to the dialog", () => {
  const r = rule(".dialog-wide input[type='search']")
  expect(prop(r.body, 'min-height')).toBe('var(--control-h)')
  expect(prop(r.body, 'background')).toBe('var(--field)')
  expect(prop(r.body, 'border')).toBe('var(--border-w) solid var(--control)')
  expect(prop(r.body, 'border-radius')).toBe('var(--radius)')
  expect(prop(r.body, 'font')).toBe('inherit')
  expect(prop(r.body, 'flex')).toBe('1 1 12rem')
  expect(
    TOP.filter(
      (x) =>
        /input\[type=.search.\]/.test(x.sel) &&
        !x.sel.startsWith('.dialog-wide'),
    ).map((x) => x.sel),
    'no global search-input rule',
  ).toEqual([])
})

test("38 B.12e (amended by 120 FU120.2): .dialog-wide fieldset label > input[type='radio'] is 1.5rem square, margin 0 and a margin-top that centres it on the first line", () => {
  const r = rule(".dialog-wide fieldset label > input[type='radio']")
  expect(prop(r.body, 'width')).toBe('1.5rem')
  expect(prop(r.body, 'height')).toBe('1.5rem')
  expect(prop(r.body, 'margin')).toBe('0')
  expect(prop(r.body, 'margin-top')).toBe(
    'calc((var(--lh) * var(--fs-body) - 1.5rem) / 2)',
  )
})
