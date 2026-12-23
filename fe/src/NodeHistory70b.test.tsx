// Brief 70 (fe/briefs/70-node-metrics.md, part B, criteria MT.18 to MT.21):
// the chart. Brief 130 moved the history off the node page into the metric
// window (#/metrics/cpu), where these pins read it; the range, loading, empty,
// failure and session pins of the old section are MetricWindow130's. The
// chart is a drawing hidden from the accessibility tree; its text (summary,
// Figures table) is the data.
import { act, cleanup, fireEvent, render, screen } from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { en, reply, startAt } from './test/bff.ts'
import { historyBff } from './test/metrics.ts'

beforeEach(() => startAt('#/metrics/cpu'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

const T0 = Date.parse('2026-12-11T09:14:00Z') / 1000

type Pt = { t: number; min: number; avg: number; max: number } | null
const pt = (
  i: number,
  min: number,
  avg: number,
  max: number,
  step = 5,
): Pt => ({
  t: T0 + i * step,
  min,
  avg,
  max,
})
const body = (
  series: Array<{ name: string; points: Pt[] }>,
  step = 5,
  range = '1h',
) => ({ range, step, series })
const CPU3 = {
  name: 'cpu',
  // per mille: avg 200, 400, 600 -> mean 400 -> 40 %; min 100 -> 10 %; max 900 -> 90 %
  points: [pt(0, 100, 200, 300), pt(1, 300, 400, 500), pt(2, 500, 600, 900)],
}

async function settle(times = 1) {
  for (let i = 0; i < times; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

/** The CPU's window, its history answered by `metricsHistory` and no
 * temperature. */
async function open({
  metricsHistory,
}: {
  metricsHistory: ReturnType<typeof body>
}) {
  historyBff((read) =>
    reply(
      200,
      read.series === 'cpu'
        ? metricsHistory
        : { ...metricsHistory, series: [] },
    ),
  )
  render(<App />)
  await screen.findByRole('heading', { level: 2 })
  await settle(3)
}

const chart = (): HTMLElement => {
  const found = screen.getByRole('main').querySelector('section')
  expect(found, 'the chart').not.toBeNull()
  return found!
}
const shown = (sec: number) =>
  new Date(sec * 1000).toLocaleString(undefined, {
    dateStyle: 'medium',
    timeStyle: 'short',
  })
/** 131 UL131.5: the time alone. */
const timeOnly = (sec: number) =>
  new Date(sec * 1000).toLocaleTimeString(undefined, { timeStyle: 'short' })

// ── MT.18: axes ─────────────────────────────────────────────────────────────

test('MT.18: the CPU axis runs 0 to 100 %, the labels are text inside the aria-hidden block', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chart()
  const hidden = c.querySelector('[aria-hidden="true"]')!
  expect(hidden.textContent).toContain('100 %')
  expect(hidden.textContent).toContain('0')
})

test('MT.18: under the plot the range start (first t) and end (last t + step) are time elements with the UTC ISO moment', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const times = [
    ...chart().querySelectorAll<HTMLTimeElement>('[aria-hidden="true"] time'),
  ]
  expect(times.map((t) => t.dateTime)).toEqual([
    new Date(T0 * 1000).toISOString(),
    new Date((T0 + 3 * 5) * 1000).toISOString(),
  ])
  // 131 UL131.5: the 1 h range inside one day shows the times alone.
  expect(times.map((t) => t.textContent)).toEqual([
    timeOnly(T0),
    timeOnly(T0 + 3 * 5),
  ])
})

// ── MT.19: the drawing ──────────────────────────────────────────────────────

test('MT.19: an inline svg, aria-hidden, viewBox 0 0 <points> 100, preserveAspectRatio none, non-scaling strokes', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const svg = chart().querySelector('svg')!
  expect(svg).not.toBeNull()
  expect(
    svg.closest('[aria-hidden="true"]') ?? svg.getAttribute('aria-hidden'),
  ).toBeTruthy()
  expect(svg.getAttribute('viewBox')).toBe('0 0 3 100')
  expect(svg.getAttribute('preserveAspectRatio')).toBe('none')
  const paths = [...svg.querySelectorAll('path, line, polyline')]
  expect(paths.length).toBeGreaterThanOrEqual(3)
  for (const p of paths)
    expect(p.getAttribute('vector-effect'), p.outerHTML).toBe(
      'non-scaling-stroke',
    )
})

test('MT.19: a gap is drawn as nothing: a run of points on each side of it is its own set of paths', async () => {
  const run = (n: number): Pt[] =>
    Array.from({ length: n }, (_, i) => pt(i, 100, 200, 300))
  await open({ metricsHistory: body([{ name: 'cpu', points: run(4) }]) })
  const whole = chart().querySelectorAll('svg path').length
  cleanup()
  startAt('#/metrics/cpu')
  const gap = run(4)
  gap[2] = null
  await open({ metricsHistory: body([{ name: 'cpu', points: gap }]) })
  const split = chart().querySelectorAll('svg path').length
  expect(whole).toBeGreaterThan(0)
  expect(split, 'two runs draw twice the paths of one').toBeGreaterThan(whole)
})

// ── MT.20: the summary ──────────────────────────────────────────────────────

test('MT.20: a series with no non-null point says no samples, muted, with no drawing and no Figures', async () => {
  await open({ metricsHistory: body([{ name: 'cpu', points: [null, null] }]) })
  const c = chart()
  expect(c.querySelector('p.muted')?.textContent).toBe(
    en('node-history-no-samples'),
  )
  expect(c.querySelector('svg')).toBeNull()
  expect(c.querySelector('details')).toBeNull()
})

// ── MT.21: Figures ──────────────────────────────────────────────────────────

const figures = (c: HTMLElement) => c.querySelector('details')!

test('MT.21: Figures is a native details, closed by default, its summary named Figures plus the chart name, its table not rendered while closed', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chart()
  const d = figures(c)
  expect(d).not.toBeNull()
  expect(d.open).toBe(false)
  expect(d.querySelector('table')).toBeNull()
  const s = d.querySelector('summary')!
  expect(s.textContent).toContain(en('node-history-figures'))
  expect(s.querySelector('span')?.textContent).toBe(
    c.querySelector('h2')!.textContent,
  )
})

test('MT.21: opened, the table has the four columns with the unit, one row per point, oldest first, figures rounded as the summary', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chart()
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const table = c.querySelector('table')!
  expect(table).not.toBeNull()
  expect([...table.querySelectorAll('th')].map((h) => h.textContent)).toEqual([
    en('node-history-time'),
    en('node-history-min', '%'),
    en('node-history-avg', '%'),
    en('node-history-max', '%'),
  ])
  const rows = [...table.querySelectorAll('tbody tr')].map((r) =>
    [...r.querySelectorAll('td')].slice(1).map((d) => d.textContent),
  )
  expect(rows).toEqual([
    ['10', '20', '30'],
    ['30', '40', '50'],
    ['50', '60', '90'],
  ])
  const t = table.querySelector('tbody tr time') as HTMLTimeElement
  expect(t.dateTime).toBe(new Date(T0 * 1000).toISOString())
  expect(table.getAttribute('aria-labelledby')).toBe(c.querySelector('h2')!.id)
  expect(c.querySelector('h2')!.id).not.toBe('')
})

test('MT.21: the time is medium date and medium time for 1 h and 4 h, short time for the rest', async () => {
  const at = (range: string) => async () => {
    await open({ metricsHistory: body([CPU3], 5, range) })
    const c = chart()
    fireEvent.click(figures(c).querySelector('summary')!)
    await settle(2)
    return c.querySelector('tbody tr time')!.textContent
  }
  const long = (s: number, ts: 'medium' | 'short') =>
    new Date(s * 1000).toLocaleString(undefined, {
      dateStyle: 'medium',
      timeStyle: ts,
    })
  expect(await at('1h')()).toBe(long(T0, 'medium'))
  cleanup()
  startAt('#/metrics/cpu')
  expect(await at('7d')()).toBe(long(T0, 'short'))
})

test('MT.21: a run of null points is one row: its first t, one cell spanning the three, No sample until the run end', async () => {
  await open({
    metricsHistory: body([
      {
        name: 'cpu',
        points: [pt(0, 100, 200, 300), null, null, pt(3, 100, 200, 300)],
      },
    ]),
  })
  const c = chart()
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const rows = [...c.querySelectorAll('tbody tr')]
  expect(rows).toHaveLength(3)
  const gap = rows[1]!
  expect(gap.querySelectorAll('td')).toHaveLength(2)
  expect(gap.querySelectorAll('td')[1]!.getAttribute('colspan')).toBe('3')
  expect((gap.querySelector('td time') as HTMLTimeElement).dateTime).toBe(
    new Date((T0 + 5) * 1000).toISOString(),
  )
  const end = gap
    .querySelectorAll('td')[1]!
    .querySelector('time') as HTMLTimeElement
  expect(end.dateTime).toBe(new Date((T0 + 3 * 5) * 1000).toISOString())
  expect(gap.querySelectorAll('td')[1]!.textContent).toContain(
    en('node-history-gap', end.textContent ?? ''),
  )
})

test('MT.21: the table sits in a div.table-scroll that is a focusable region named by the h2', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chart()
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const box = c.querySelector('div.table-scroll')!
  expect(box.contains(c.querySelector('table'))).toBe(true)
  expect(box.getAttribute('tabindex')).toBe('0')
  expect(box.getAttribute('role')).toBe('region')
  expect(box.getAttribute('aria-labelledby')).toBe(c.querySelector('h2')!.id)
})

// ── History review (coordinator, 2026-12-12) ────────────────────────────────

test('MT.21 (history review D1): clicking the Figures summary opens the details and renders the table, a second click closes it and the table is gone', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const d = figures(chart())
  const summary = d.querySelector('summary')!
  fireEvent.click(summary)
  await settle(2)
  expect(d.open, 'open after the first click').toBe(true)
  expect(d.querySelector('table'), 'the table after the first click').not.toBe(
    null,
  )
  fireEvent.click(summary)
  await settle(2)
  expect(d.open, 'closed after the second click').toBe(false)
  expect(d.querySelector('table'), 'no table after the second').toBeNull()
})

test('MT.21 (history review D1): a details opened natively (open set, then its toggle event, as a keyboard activation does) renders the table', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const d = figures(chart())
  await act(async () => {
    d.open = true
    d.dispatchEvent(new Event('toggle'))
  })
  await settle(2)
  expect(d.open).toBe(true)
  expect(d.querySelector('table'), 'the table after a native open').not.toBe(
    null,
  )
})

test('MT.19 (history review D2): under forced colours the band has no fill (fill: none), not Canvas', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const blocks = [...css.matchAll(/@media \(forced-colors: active\) \{/g)]
  const rules: string[] = []
  for (const m of blocks) {
    let depth = 1
    let i = m.index! + m[0].length
    const start = i
    for (; i < css.length && depth > 0; i++) {
      if (css[i] === '{') depth++
      else if (css[i] === '}') depth--
    }
    const block = css.slice(start, i - 1)
    for (const r of block.matchAll(/\.node-history-band\s*\{([^}]*)\}/g))
      rules.push(r[1]!)
  }
  expect(rules.length, 'a forced-colours rule for the band').toBe(1)
  expect(rules[0]).toMatch(/fill:\s*none/)
})

// The cascade winner of every forced-colours rule against the base rules of
// the same element (same last compound, same property): equal specificity is
// won by the later rule, and a @media adds none, so a forced rule written
// before its base is dead. Specificity counts ids, then classes, attributes
// and pseudo-classes, then types and pseudo-elements.
function specificity(selector: string): number[] {
  const s = selector.replace(/\[[^\]]*\]/g, '[a]')
  const ids = (s.match(/#[\w-]+/g) ?? []).length
  const classes =
    (s.match(/\.[\w-]+/g) ?? []).length +
    (s.match(/\[a\]/g) ?? []).length +
    (s.match(/(?<!:):(?!:)[\w-]+/g) ?? []).length
  const types =
    (s.match(/::[\w-]+/g) ?? []).length +
    (s.match(/(?:^|[\s>+~])[a-z][\w-]*/gi) ?? []).length
  return [ids, classes, types]
}

function beats(a: number[], b: number[]): number {
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i]! - b[i]!
  return 0
}

type Rule = { selector: string; props: string[]; at: number; forced: boolean }

function sheetRules(css: string): Rule[] {
  const out: Rule[] = []
  const walk = (from: number, to: number, forced: boolean, top: boolean) => {
    let i = from
    while (i < to) {
      const open = css.indexOf('{', i)
      if (open < 0 || open >= to) return
      let depth = 1
      let j = open + 1
      for (; j < to && depth > 0; j++) {
        if (css[j] === '{') depth++
        else if (css[j] === '}') depth--
      }
      const head = css.slice(i, open).trim()
      if (head.startsWith('@')) {
        if (/^@media \(forced-colors: active\)/.test(head))
          walk(open + 1, j - 1, true, false)
      } else if (forced || top) {
        const props = [...css.slice(open + 1, j - 1).matchAll(/([\w-]+)\s*:/g)]
          .map((m) => m[1]!)
          .filter((p) => !p.startsWith('--'))
        for (const sel of head.split(',')) {
          out.push({ selector: sel.trim(), props, at: i, forced })
        }
      }
      i = j
    }
  }
  walk(0, css.length, false, true)
  return out
}

const lastCompound = (sel: string) =>
  sel
    .trim()
    .split(/[\s>+~]+/)
    .pop()!

test('MT.19 (history review D4): every forced-colours rule wins the cascade over the base rules of its element', () => {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  const rules = sheetRules(css)
  const forced = rules.filter((r) => r.forced)
  expect(forced.length, 'forced-colours rules were read').toBeGreaterThan(3)
  const lost: string[] = []
  for (const f of forced) {
    for (const b of rules.filter(
      (r) =>
        !r.forced &&
        lastCompound(r.selector) === lastCompound(f.selector) &&
        r.props.some((p) => f.props.includes(p)),
    )) {
      const d = beats(specificity(f.selector), specificity(b.selector))
      if (d < 0 || (d === 0 && f.at < b.at))
        lost.push(`${f.selector} loses to ${b.selector}`)
    }
  }
  expect(lost).toEqual([])
})

test('MT.18, MT.21 (history review D3): an answer whose range is none of the five uses the answer step for the end time and the gap end, not the picker step', async () => {
  const odd = 777
  await open({
    metricsHistory: body(
      [
        {
          name: 'cpu',
          points: [pt(0, 100, 200, 300, odd), null, pt(2, 100, 200, 300, odd)],
        },
      ],
      odd,
      '99x',
    ),
  })
  const c = chart()
  const times = [...c.querySelectorAll<HTMLTimeElement>('time')]
  expect(times[1]!.dateTime, 'the plot end is last t + the answer step').toBe(
    new Date((T0 + 2 * odd + odd) * 1000).toISOString(),
  )
  fireEvent.click(figures(c).querySelector('summary')!)
  await settle(2)
  const gap = c.querySelectorAll('tbody tr')[1]!
  const end = gap.querySelectorAll('td')[1]!.querySelector('time')!
  expect(end.dateTime, 'the gap end is the next point t').toBe(
    new Date((T0 + 2 * odd) * 1000).toISOString(),
  )
})

// ── The design review of 2026-12-12 (r717074): MT.18, MT.19, MT.21 ────────

const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** The declarations of the sheet's rules whose selector list holds `selector`. */
function declsOf(selector: string): string {
  const out: string[] = []
  for (const m of SHEET.matchAll(/(?<=^|[};])\s*([^{}@;]+)\{([^{}]*)\}/g)) {
    const sels = m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' '))
    if (sels.includes(selector)) out.push(m[2]!)
  }
  return out.join('\n')
}
const declared = (body: string, name: string, value: string) =>
  new RegExp(`(^|[;\\s])${name}\\s*:\\s*${value}\\s*(;|$)`).test(body)

test('MT.19 (history review D1): a CPU point of 110 per mille draws its average at y 89, not at the top', async () => {
  await open({
    metricsHistory: body([
      { name: 'cpu', points: [pt(0, 50, 110, 200), pt(1, 50, 110, 200)] },
    ]),
  })
  const c = chart()
  const d = c.querySelector('.node-history-avg')!.getAttribute('d')!
  expect(d).toMatch(/^M 0 /)
  expect(Number(d.split(' ')[2]), 'the first y').toBeCloseTo(89, 1)
})

test('MT.18 (history review D2): the axis labels stand beside the plot: .node-history-plot is a grid of a label column and the svg column', () => {
  const plot = declsOf('.node-history-plot')
  expect(declared(plot, 'display', 'grid')).toBe(true)
  // NH70c amended this: the label column is no longer plain `auto` (the top
  // label's width pushed each svg right by a different amount); the shared
  // width is pinned in the NH70c test below, on the same rule.
  expect(plot).toMatch(/grid-template-columns\s*:/)
  const svg = declsOf('.node-history-plot > svg')
  expect(svg, 'the svg is in column 2').toMatch(
    /grid-(area|column)\s*:\s*(1\s*\/\s*2|2)/,
  )
  const labels = declsOf('.node-history-axis-top')
  expect(labels, 'the labels are in column 1').toMatch(
    /grid-(area|column)\s*:\s*(\d+\s*\/\s*1|1)/,
  )
})

test('MT.21 (history review, user 2026-12-12): the open Figures table scrolls in a box capped at 20rem and does not break words anywhere', () => {
  const box = declsOf('.node-history-figures .table-scroll')
  expect(declared(box, 'max-height', '20rem')).toBe(true)
  expect(declared(box, 'overflow-y', 'auto')).toBe(true)
  expect(
    declared(declsOf('.node-history-table'), 'overflow-wrap', 'normal'),
  ).toBe(true)
})

// ── NH70c: the plot's grid holds its times (brief 70 MT.18, the designer's
// finding of 2026-12-12) ──────────────────────────────────────────────────────
// The label column was `auto`, so each chart's svg was pushed right by its own
// top label's width (about 40 px for "100 %", 68 px for "65536 MiB") and the
// side-by-side plots started at different x; the times row stood outside the
// plot at the full chart width, so the range's start sat under the labels, not
// under the first point. The fix: the times row moves inside .node-history-plot
// at row 3, column 2, and the label column takes one shared width for every
// chart (the designer proposes minmax(4.5rem, auto); any single value that is
// not plain auto answers).

/** The tracks of a grid-template-columns value: the whitespace between tracks
 * splits, the whitespace inside a function (minmax(4.5rem, auto)) does not. */
function tracks(value: string): string[] {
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

/** The value of the `prop` declaration of a rule body, null when absent. */
function valueIn(body: string, prop: string): string | null {
  const m = new RegExp(`(^|[;\\s])${prop}\\s*:\\s*([^;}]+)`).exec(body)
  return m ? m[2]!.trim() : null
}

test('MT.18 (NH70c): the times row is a child of the plot grid, not a sibling after it, its two moments and the hidden block unchanged', async () => {
  await open({ metricsHistory: body([CPU3]) })
  const c = chart()
  const plots = [...c.querySelectorAll('.node-history-plot')]
  expect(plots).toHaveLength(1)
  const times = [...c.querySelectorAll('.node-history-times')]
  expect(times).toHaveLength(1)
  expect(
    times[0]!.parentElement,
    "the times row is the plot's own child, not a sibling after it",
  ).toBe(plots[0]!)
  const moments = [...times[0]!.querySelectorAll('time')]
  expect(moments.map((t) => t.dateTime)).toEqual([
    new Date(T0 * 1000).toISOString(),
    new Date((T0 + 3 * 5) * 1000).toISOString(),
  ])
  expect(moments.map((t) => t.textContent)).toEqual([
    timeOnly(T0),
    timeOnly(T0 + 3 * 5),
  ])
  expect(
    times[0]!.closest('[aria-hidden="true"]'),
    'the times stay inside the drawing block hidden from the tree',
  ).not.toBeNull()
})

test("MT.18 (NH70c): the plot grid's label column is one shared width, not plain auto", () => {
  const plot = declsOf('.node-history-plot')
  const cols = /grid-template-columns\s*:\s*([^;}]+)/.exec(plot)
  expect(cols, 'the plot declares grid-template-columns').not.toBeNull()
  const cols2 = tracks(cols![1]!)
  expect(
    cols2.length,
    'a label column and the plot column',
  ).toBeGreaterThanOrEqual(2)
  expect(
    cols2[0]!.replace(/\s+/g, ' ').trim(),
    'the label column is a width every chart takes the same, not plain auto',
  ).not.toBe('auto')
})

test('MT.18 (NH70c): the times rule stands in the plot grid at row 3, column 2, and spans no full width', () => {
  const times = declsOf('.node-history-times')
  expect(times, 'the times rule is on the sheet').not.toBe('')
  const norm = (v: string) => v.replace(/\s+/g, ' ').trim()
  const area = valueIn(times, 'grid-area')
  const column =
    valueIn(times, 'grid-column') ?? valueIn(times, 'grid-column-start')
  const row = valueIn(times, 'grid-row') ?? valueIn(times, 'grid-row-start')
  const placed =
    (area !== null && /^3 \/ 2(?:\s|$|\/)/.test(norm(area))) ||
    (column !== null &&
      row !== null &&
      (norm(column) === '2' || norm(column) === '2 / 3') &&
      (norm(row) === '3' || norm(row) === '3 / 4'))
  expect(
    placed,
    'the times row stands at row 3, column 2 of the plot grid',
  ).toBe(true)
  expect(
    norm(times),
    'the times rule declares no full-width column span',
  ).not.toMatch(
    /grid-(?:column|area)\s*:\s*[^;{}]*\b(?:1\s*\/\s*(?:-1|3)|span\s+2)\b/,
  )
})

// ── Brief 131 (fe/briefs/131-web-ui-leftovers.md), UL131.4 and UL131.5 ──

/** A moment built from local parts, so midnight is local. */
const local = (day: number, h: number, m: number, s: number) =>
  new Date(2026, 11, day, h, m, s).getTime() / 1000

/** The two times under the CPU's plot with `range` chosen, three points of
 * `step` seconds from `start`. */
async function ends(range: string, start: number, step: number) {
  const points: Pt[] = [0, 1, 2].map((i) => ({
    t: start + i * step,
    min: 100,
    avg: 200,
    max: 300,
  }))
  historyBff((read) =>
    reply(200, {
      range: read.range,
      step: read.range === range ? step : 5,
      series: read.series === 'cpu' ? [{ name: 'cpu', points }] : [],
    }),
  )
  render(<App />)
  await screen.findByRole('heading', { level: 2 })
  await settle(3)
  if (range !== '1h') {
    fireEvent.click(
      screen.getByRole('radio', { name: en(`node-history-range-${range}`) }),
    )
    await settle(5)
  }
  return [...chart().querySelectorAll('.node-history-times time')].map(
    (t) => t.textContent,
  )
}

test.each([
  ['1h', 5],
  ['4h', 20],
])(
  '131 UL131.5: at %s inside one local day both ends show the time alone',
  async (range, step) => {
    const start = local(11, 10, 14, 0)
    expect(await ends(range, start, step)).toEqual([
      timeOnly(start),
      timeOnly(start + 3 * step),
    ])
  },
)

test.each([
  ['1h across local midnight', '1h', local(11, 23, 59, 50), 5],
  ['1h ending exactly at 00:00', '1h', local(11, 23, 59, 45), 5],
  ['24h inside one day', '24h', local(11, 10, 14, 0), 120],
])(
  '131 UL131.5: %s shows both ends dated (guard)',
  async (_n, range, start, step) => {
    expect(await ends(range, start, step)).toEqual([
      shown(start),
      shown(start + 3 * step),
    ])
  },
)

test('131 UL131.5: the last moment is right-aligned when it wraps (sheet text)', () => {
  expect(
    declared(
      declsOf('.node-history-times > :last-child'),
      'text-align',
      'right',
    ),
  ).toBe(true)
})

test('131 UL131.5: each moment under the plot balances its lines (design review, sheet text)', () => {
  expect(
    declared(declsOf('.node-history-times > time'), 'text-wrap', 'balance'),
  ).toBe(true)
})

test('131 UL131.4: below 45em the plot takes the whole width, the labels above and under it, in a block after the plot svg rule (sheet text)', () => {
  const sheet = SHEET.replace(/\s+/g, ' ')
  const base = sheet.indexOf('.metric-chart .node-history-plot > svg {')
  expect(base).toBeGreaterThan(-1)
  const blocks: Array<{ at: number; body: string }> = []
  const head = '@media (max-width: 44.99875em) {'
  for (
    let at = sheet.indexOf(head);
    at >= 0;
    at = sheet.indexOf(head, at + 1)
  ) {
    let depth = 1
    let i = at + head.length
    while (depth > 0 && i < sheet.length) {
      if (sheet[i] === '{') depth += 1
      if (sheet[i] === '}') depth -= 1
      i += 1
    }
    blocks.push({ at, body: sheet.slice(at + head.length, i - 1) })
  }
  const mine = blocks.find((b) =>
    b.body.includes('.metric-chart .node-history-plot'),
  )
  expect(mine, 'the narrow block of the metric chart').toBeDefined()
  expect(mine!.at).toBeGreaterThan(base)
  const rule = (selector: string) =>
    new RegExp(`${selector.replace(/[.>]/g, '\\$&')} \\{([^{}]*)\\}`).exec(
      mine!.body,
    )?.[1] ?? ''
  const plot = rule('.metric-chart .node-history-plot')
  expect(declared(plot, 'grid-template-columns', '1fr')).toBe(true)
  expect(declared(plot, 'grid-template-rows', 'auto 1fr auto auto')).toBe(true)
  for (const [selector, area] of [
    ['.metric-chart .node-history-plot > svg', '2 / 1'],
    ['.metric-chart .node-history-axis-zero', '3 / 1'],
    ['.metric-chart .node-history-times', '4 / 1'],
  ])
    expect(declared(rule(selector!), 'grid-area', area!), selector).toBe(true)
})
