// Brief 71 LG.4 (fe/briefs/71-log-screen.md), the picker's looks, read from
// index.css as text (jsdom applies no sheet). The brief names no class: the
// nav is `logs-picker` and each link `logs-pick` (the coordinator's choice,
// 2026-12-12). The picker is the nav's pill (--radius-pill, at least 32 px
// high, padding --space-1 --space-3, 71 LV7A3 D1), --space-2 apart, wrapping; the current
// log the nav's current style, with Highlight in forced colours; an instance
// name one line with an ellipsis past 16rem.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { sels: string[]; body: string; forced: boolean }

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => {
  const at = m.index ?? 0
  const media = CSS.slice(0, at).lastIndexOf('@media')
  const depth =
    (CSS.slice(0, at).match(/\{/g) ?? []).length -
    (CSS.slice(0, at).match(/\}/g) ?? []).length
  const header = media === -1 ? '' : CSS.slice(media, CSS.indexOf('{', media))
  return {
    sels: m[1].split(',').map((s) => s.trim().replace(/\s+/g, ' ')),
    body: m[2],
    forced: depth > 0 && /forced-colors:\s*active/.test(header),
  }
})

const picks = (r: Rule) => r.sels.some((s) => /\.logs-pick/.test(s))
const isState = (r: Rule) => r.sels.every((s) => /aria-current/.test(s))
const named = (r: Rule) => r.sels.filter((s) => /\.logs-pick/.test(s))

/** The declarations of the picker's resting rules (no current state, no forced colours). */
const resting = RULES.filter((r) => picks(r) && !r.forced && !isState(r))
  .map((r) => r.body)
  .join('\n')
const current = RULES.filter((r) => picks(r) && !r.forced && isState(r))
  .map((r) => r.body)
  .join('\n')
const forced = RULES.filter((r) => picks(r) && r.forced)
  .map((r) => r.body)
  .join('\n')

const has = (body: string, name: string, value: string) =>
  new RegExp(`(^|[;\\s])${name}\\s*:\\s*${value}\\s*(;|$)`).test(body)

test('71 LG.4: index.css styles the picker at all: a rule names logs-pick for the nav and one for the links', () => {
  const sels = RULES.filter(picks).flatMap(named)
  expect(sels.some((s) => /\.logs-picker\b/.test(s))).toBe(true)
  expect(sels.some((s) => /\.logs-pick(\b(?!er)|$)/.test(s))).toBe(true)
})

test('71 LG.4: the list is a wrapping row, --space-2 apart, with no bullets', () => {
  expect(has(resting, 'list-style', 'none')).toBe(true)
  expect(has(resting, 'display', 'flex')).toBe(true)
  expect(has(resting, 'flex-wrap', 'wrap')).toBe(true)
  expect(has(resting, 'gap', 'var\\(--space-2\\)')).toBe(true)
})

test('71 LG.4: a link is a pill, at least 32 px high, padding --space-1 --space-3 (LV7A3 D1)', () => {
  expect(has(resting, 'border-radius', 'var\\(--radius-pill\\)')).toBe(true)
  expect(has(resting, 'min-height', '32px')).toBe(true)
  expect(has(resting, 'padding', 'var\\(--space-1\\) var\\(--space-3\\)')).toBe(
    true,
  )
})

test('71 LG.4: the current log takes --accent-soft, --accent and weight 600', () => {
  expect(has(current, 'background', 'var\\(--accent-soft\\)')).toBe(true)
  expect(has(current, 'color', 'var\\(--accent\\)')).toBe(true)
  expect(has(current, 'font-weight', '600')).toBe(true)
})

test('71 LG.4: in forced colours the current log takes Highlight', () => {
  expect(forced).toMatch(/\bHighlight\b/)
})

test('71 LG.4: an instance name is one line with an ellipsis past 16rem, the cap on the item (LV7A3 D2)', () => {
  expect(has(resting, 'max-width', 'min\\(16rem, 100%\\)')).toBe(true)
  expect(has(resting, 'white-space', 'nowrap')).toBe(true)
  expect(has(resting, 'overflow', 'hidden')).toBe(true)
  expect(has(resting, 'text-overflow', 'ellipsis')).toBe(true)
})
