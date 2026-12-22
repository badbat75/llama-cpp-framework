// KA3 (the designer's review of brief 77, 2026-12-13, fe/): the gateway
// section's explanatory lines at 45em and up. The queue-off line, the memory
// line and the derived keepalive line are each a p.intro or a p.notice
// directly after a fieldset.field; the sheet's rule aligned only the
// paragraph no field follows (`:not(:has(+ fieldset.field))`), so the
// queue-off and memory lines, each followed by a field, sat at the section's
// edge while the keepalive line sat at the control column. The fix the review
// names: the rule names both line classes after a field,
// `fieldset.field + p.intro, fieldset.field + p.notice`, keeping the control
// column offset in the same 45em media block; the restart note, which follows
// a paragraph and never a field, is left out by the selector's shape (brief 123
// SL123.11 places it with Save).
// The reader is the small local copy Reflow.test.ts keeps (those files export
// no helper and importing a test file would register its tests here); the
// rule parsing follows NodeHistoryAlign78.test.ts and the at-rule ranges
// HearthH9b.test.ts. What jsdom cannot see is the alignment itself (the
// designer's measurement, the shots in build/ux-review/ka2-gn1/): the three
// lines starting at the control column from 45em up.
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
  at: number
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
  at: m.index ?? 0,
  depth: opened(m.index ?? 0),
}))

// The end of the at-rule block that starts at this offset, by its matched
// closing brace.
const rangeEndIn = (open: number): number => {
  let end = open
  let depth = 0
  for (; end < CSS.length; end++) {
    if (CSS[end] === '{') depth++
    else if (CSS[end] === '}' && --depth === 0) return end
  }
  throw new Error(`the braces of the block at ${open} never close`)
}

/** The [open, end] range of every block written with this at-rule header. */
const rangesOf = (header: string): [number, number][] => {
  const ranges: [number, number][] = []
  let from = 0
  for (;;) {
    const at = CSS.indexOf(header, from)
    if (at < 0) return ranges
    const end = rangeEndIn(at)
    ranges.push([at, end])
    from = end + 1
  }
}

// The 45em media block(s): the field grid's own block is one of them. The
// review keeps the rule in a 45em block (a media block adds no specificity,
// and the alignment applies at 45em and up alike).
const FORTYFIVE = '@media (min-width: 45em)'
const rulesIn45 = RULES.filter((r) =>
  rangesOf(FORTYFIVE).some(([open, end]) => r.at > open && r.at < end),
)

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

// The selector list's parts: a comma inside a function (:is(...)) does not
// split.
const splitList = (sel: string): string[] => {
  const out: string[] = []
  let depth = 0
  let cur = ''
  for (const ch of sel) {
    if (ch === '(') depth += 1
    else if (ch === ')') depth -= 1
    if (ch === ',' && depth === 0) {
      out.push(cur)
      cur = ''
    } else cur += ch
  }
  out.push(cur)
  return out
}

/** The bare names of the explanatory line classes ('intro', 'notice') a
 * selector part names directly after a field: `fieldset.field + p.intro` or
 * `+ p.notice`, or an :is()/:where() list naming them after the same field. */
const linesAfterField = (part: string): string[] => {
  const m = /^fieldset\.field\+(.+)$/.exec(part)
  if (!m) return []
  const target = m[1]!
  const inner = /^:(?:is|where)\((.*)\)$/.exec(target)?.[1] ?? target
  return inner
    .split(',')
    .map((s) => s.trim())
    .filter((s) => s === 'p.intro' || s === 'p.notice')
    .map((s) => s.slice(2))
}

// The control column offset the rule carries: the field grid's label column
// plus its column gap, the same two values the grid takes (the sheet's 68
// GQ5b comment above the rule names them).
const CONTROL_COLUMN = 'calc(min(15.5rem, 45%) + var(--space-4))'

// ── KA3 1: the old selector is gone ────────────────────────────────────────

test('KA3 1: no rule in the sheet holds :has(+ fieldset.field): the :not() that aligned only the paragraph no field follows is retired whole', () => {
  const holders = RULES.filter((r) =>
    r.compact.includes(':has(+fieldset.field)'),
  )
  expect(
    holders.map((r) => r.compact),
    'the review retires the selector whole: a rule kept beside the new one would still align a paragraph no field follows and nothing else (KA3)',
  ).toEqual([])
})

// ── KA3 2: the new rule names both line classes after a field ──────────────

test('KA3 2: inside @media (min-width: 45em) a rule names p.intro and p.notice directly after a fieldset.field and declares the control column offset calc(min(15.5rem, 45%) + var(--space-4))', () => {
  const covered = new Set<string>()
  for (const r of rulesIn45) {
    if (norm(prop(r.body, 'margin-inline-start')) !== CONTROL_COLUMN) continue
    for (const part of splitList(r.compact))
      for (const line of linesAfterField(part)) covered.add(line)
  }
  expect(
    [...covered].sort(),
    "the queue-off line (p.intro, followed by the Queue wait field), the memory line (p.intro, or p.notice past the node's RAM) and the keepalive derived line (p.intro) all start at the control column from 45em up; the restart note follows a paragraph, never a field, so this selector leaves it out: its place is the wrapper of the section's end (brief 123 SL123.11)",
  ).toEqual(['intro', 'notice'])
})
