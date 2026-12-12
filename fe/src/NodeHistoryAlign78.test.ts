// NH1 (the designer's review of 2026-12-12, fe/): the node page's Usage
// history charts. The charts sit in one grid (.node-history-grid, brief 70
// MT.26) and each lays its own rows out from its own top, so a chart whose
// summary line wraps to two lines starts its plot lower than its neighbour's
// in the same row, and the plot's label column touches the plot. The fix the
// review names: the chart becomes a subgrid of the grid (display: grid,
// grid-template-rows: subgrid over grid-row: span 4; its children the h3, the
// summary p, the plot's wrapper div and the Figures details, two without
// samples) with row-gap: 0, so the parts keep standing --space-2 apart by the
// margin rule the sheet already carries; and the plot gains
// column-gap: var(--space-2) between its label column, which stays
// minmax(4.5rem, auto) to fit the widest label such as 131072 MiB, and the
// plot. The reader is the small local copy Reflow.test.ts keeps (those files
// export no helper and importing a test file would register its tests here);
// the tracks split is NodeHistory70b.test.tsx's.
// What jsdom cannot see is the designer's measurement (fe/ux): the plots of
// one row starting at the same y at 1280 px and 320 px while the summary
// lines wrap to different heights, and the gap between a label and the plot.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = {
  compact: string
  body: string
  depth: number
}

// Rules opened before this offset: the nesting level of the rule that starts
// there, 0 at the top level.
const opened = (upto: number): number =>
  (CSS.slice(0, upto).match(/\{/g) ?? []).length -
  (CSS.slice(0, upto).match(/\}/g) ?? []).length

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  // Whitespace dropped: the selector is written over several lines.
  compact: m[1]!.replace(/\s+/g, ''),
  body: m[2]!,
  depth: opened(m.index ?? 0),
}))

// The value of a declaration; the last one when a block repeats the property.
const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val
}

// A value, as written, with the whitespace a formatter may have put in
// collapsed to one space.
const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

const single = (list: Rule[], what: string): Rule => {
  if (list.length !== 1)
    throw new Error(
      `expected exactly one rule: ${what}, found ${list.length}` +
        (list.length ? ` (${list.map((r) => r.compact).join(' | ')})` : ''),
    )
  return list[0]!
}

// The top-level rule whose selector is exactly this.
const topBy = (sel: string, what: string): Rule =>
  single(
    RULES.filter((r) => r.depth === 0 && r.compact === sel.replace(/\s+/g, '')),
    `the top-level rule whose selector is exactly "${sel}" (${what})`,
  )

/** The tracks of a grid-template-columns value: the whitespace between tracks
 * splits, the whitespace inside a function (minmax(4.5rem, auto)) does not. */
const tracks = (value: string): string[] => {
  const out: string[] = []
  let depth = 0
  let cur = ''
  for (const ch of value) {
    if (ch === '(') depth += 1
    else if (ch === ')') depth -= 1
    if (depth === 0 && /\s/.test(ch)) {
      if (cur) out.push(cur)
      cur = ''
    } else {
      cur += ch
    }
  }
  if (cur) out.push(cur)
  return out
}

// ── NH1 1: the chart is a subgrid of the history grid ─────────────────────

test('NH1 1: .node-history-chart is a subgrid of the history grid: display: grid, grid-template-rows: subgrid, grid-row: span 4, row-gap: 0, and the parts keep standing --space-2 apart by the margin rule', () => {
  const chart = topBy('.node-history-chart', 'the chart rule')
  expect(
    norm(prop(chart.body, 'display')),
    'the chart is a grid whose rows the parent grid lays out (NH1 1)',
  ).toBe('grid')
  expect(
    norm(prop(chart.body, 'grid-template-rows')),
    "the chart's rows (the h3, the summary p, the plot's wrapper div, the Figures details; two without samples) are the grid's own rows, so the plots of one row start at the same y whatever height the summary lines wrap to (NH1 1)",
  ).toBe('subgrid')
  expect(
    norm(prop(chart.body, 'grid-row')),
    'the chart spans the four rows of the grid it sits in (NH1 1)',
  ).toBe('span 4')
  expect(
    norm(prop(chart.body, 'row-gap')),
    'no row gap of its own: the space between the parts stays the margin rule below (NH1 1)',
  ).toBe('0')
  const spacing = topBy('.node-history-chart > * + *', 'the parts spacing rule')
  expect(
    norm(prop(spacing.body, 'margin-top')),
    'the rule NH1 keeps: with the row gap at 0 it still sets the spacing between the parts (NH1 1)',
  ).toBe('var(--space-2)')
})

// ── NH1 2: the plot's label column keeps its width and gains a gap ────────

test('NH1 2: .node-history-plot keeps its first column minmax(4.5rem, auto) and gains column-gap: var(--space-2) between the label column and the plot', () => {
  const plot = topBy('.node-history-plot', 'the plot rule')
  const cols = norm(prop(plot.body, 'grid-template-columns'))
  expect(cols, 'the plot lays its two columns out (MT.18)').not.toBe('')
  const cols2 = tracks(cols)
  expect(
    cols2.length,
    'a label column and the plot column',
  ).toBeGreaterThanOrEqual(2)
  expect(
    norm(cols2[0]!),
    'the label column fits the widest label such as 131072 MiB and stays as NH70c left it (NH1 2)',
  ).toBe('minmax(4.5rem, auto)')
  expect(
    norm(prop(plot.body, 'column-gap')),
    'the axis labels touch the plot today: the gap between the label column and the plot (NH1 2)',
  ).toBe('var(--space-2)')
})

// ── NH1 3: the two rules stand at every width ──────────────────────────────

test('NH1 3: the chart and the plot rules are one rule each at the top level, so they apply at 1280 px and 320 px alike, and the grid keeps its grid-template-columns', () => {
  for (const [sel, what] of [
    ['.node-history-chart', 'the chart rule'],
    ['.node-history-plot', 'the plot rule'],
  ] as const)
    expect(
      RULES.filter((r) => r.compact === sel).map((r) => r.depth),
      `${what}: one rule, at the top level, where it applies at 1280 px and 320 px alike (a media block adds none); a copy inside a media query would undo the alignment at that width (NH1 3)`,
    ).toEqual([0])
  expect(
    norm(
      prop(
        topBy('.node-history-grid', 'the grid rule').body,
        'grid-template-columns',
      ),
    ),
    'the grid keeps the columns MT.26 gave it: NH1 changes what the charts do inside it, not the grid (NH1 3)',
  ).toBe('repeat(auto-fill, minmax(min(100%, 20rem), 1fr))')
})
