// Brief 28, slice V2f (fe/briefs/28-names.md, section 3, 28 V2f.1 to V2f.6): the
// Server profiles list's folded layout and the pencil's size at 200 % text. The
// stylesheet is read as text, as Reflow.test.ts reads it. jsdom applies no
// sheet and draws no box, so what a rule WINS is computed here: a declaration
// is the cascade's winner for a width when it is the most specific matching
// selector among the rules that apply at that width (a @media block applies
// when its width condition holds, a forced-colours or colour-scheme block does
// not), and the later rule wins a tie. The geometry (the 320 px box, the minus
// in view, 200 % text) is the UX check's `server-profiles-narrow` probe.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = {
  flat: string
  parts: string[]
  body: string
  at: number
}

// The rule regex of Reflow.test.ts: a selector list, then its declarations
// (the at-rule headers are not matched: their braces open the blocks below).
const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => {
  const flat = m[1]!.trim().replace(/\s+/g, ' ')
  return {
    flat,
    parts: flat.split(',').map((p) => p.trim()),
    body: m[2]!,
    at: m.index ?? 0,
  }
})

// The offset of the brace that closes the block opened at `open`.
const rangeEnd = (open: number): number => {
  const start = CSS.indexOf('{', open)
  let depth = 0
  for (let i = start; i < CSS.length; i++) {
    if (CSS[i] === '{') depth++
    if (CSS[i] === '}' && --depth === 0) return i
  }
  throw new Error(`the block at ${open} is never closed`)
}

// Every @media block: its condition and its range.
const MEDIA: Array<{ head: string; open: number; end: number }> = [
  ...CSS.matchAll(/@media([^{]+)\{/g),
].map((m) => ({
  head: m[1]!.trim(),
  open: m.index ?? 0,
  end: rangeEnd(m.index ?? 0),
}))

// The @media conditions a rule sits in.
const mediaOf = (at: number): string[] =>
  MEDIA.filter((b) => at > b.open && at < b.end).map((b) => b.head)

// Whether one condition holds at a viewport width in px. A width condition is
// read in px (16 px to the em or the rem); any other condition (colour scheme,
// forced colours, height) does not hold in the check's light, non-forced
// viewport.
const holds = (head: string, width: number): boolean => {
  const m = /^\(\s*(min|max)-width:\s*([\d.]+)(px|em|rem)\s*\)$/.exec(head)
  if (!m) return false
  const px = Number(m[2]) * (m[3] === 'px' ? 1 : 16)
  return m[1] === 'min' ? width >= px : width <= px
}

// Whether a rule applies at a width: every @media it sits in holds there.
const applies = (at: number, width: number): boolean =>
  mediaOf(at).every((h) => holds(h, width))

// The value of a declaration; the last one when a block repeats it.
const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val.replace(/\s+/g, ' ')
}

// The specificity of one selector, as (ids, classes and attributes and
// pseudo-classes, elements). Enough for the selectors of this sheet.
const specificity = (sel: string): [number, number, number] => {
  const ids = (sel.match(/#[\w-]+/g) ?? []).length
  const classes =
    (sel.match(/\.[\w-]+/g) ?? []).length +
    (sel.match(/\[[^\]]*\]/g) ?? []).length +
    (sel.match(/:(?!:)[\w-]+(\([^)]*\))?/g) ?? []).length
  const elements = sel
    .replace(/\[[^\]]*\]/g, ' ')
    .replace(/:(?!:)[\w-]+(\([^)]*\))?/g, ' ')
    .replace(/[#.][\w-]+/g, ' ')
    .split(/[\s>+~]+/)
    .filter((t) => /^[a-z][\w-]*$/i.test(t)).length
  return [ids, classes, elements]
}

const cmpSpec = (a: number[], b: number[]): number => {
  for (let i = 0; i < 3; i++) if (a[i] !== b[i]) return a[i]! - b[i]!
  return 0
}

type Win = { value: string; spec: number[]; at: number; sel: string }

// The cascade's winner for a property at a width, among the selectors that
// `match` picks. null when no applying rule sets it.
const winner = (
  name: string,
  width: number,
  match: (part: string) => boolean,
): Win | null => {
  let best: Win | null = null
  for (const r of RULES) {
    const value = prop(r.body, name)
    if (value === '' || !applies(r.at, width)) continue
    for (const part of r.parts) {
      if (!match(part)) continue
      const cand: Win = {
        value,
        spec: specificity(part),
        at: r.at,
        sel: part,
      }
      if (
        best === null ||
        cmpSpec(cand.spec, best.spec) > 0 ||
        (cmpSpec(cand.spec, best.spec) === 0 && cand.at > best.at)
      )
        best = cand
    }
  }
  return best
}

// The matchers of the Server profiles list's cells, its heads and its line.
const SERVER = (p: string): boolean => p.includes('.server-profiles')
const tagsCell = (p: string): boolean =>
  SERVER(p) && /\btd\b/.test(p) && p.includes('nth-child(2)')
const tagsHead = (p: string): boolean =>
  SERVER(p) && /\bth\b/.test(p) && p.includes('nth-child(2)')
const usedByCell = (p: string): boolean =>
  SERVER(p) && /\btd\b/.test(p) && p.includes('nth-child(3)')
const nameCell = (p: string): boolean =>
  SERVER(p) &&
  /\btd\b/.test(p) &&
  p.includes('first-child') &&
  !p.includes('.muted')
// The muted line the name cell shows below 480 px (V2f.1).
const line = (p: string): boolean => SERVER(p) && p.includes('.muted')

// The width the narrow block is read at, and the fold's edge (480 px).
const NARROW = 320
const WIDE = 480

// ── 28 V2f.1: the tags fold into the name cell below 480 px ──────────────

test('28 V2f.1: the tags line is shown below 480 px and hidden at 480 px and wider', () => {
  expect(
    winner('display', NARROW, line)?.value,
    '28 V2f.1: below 480 px the muted line of the name cell shows (display: block), where the Tags cell is folded into it',
  ).toBe('block')
  expect(
    winner('display', WIDE, line)?.value,
    '28 V2f.1: at 480 px and wider the line is display: none, so a screen reader meets the tags once, in the Tags cell (1.3.1)',
  ).toBe('none')
})

test('28 V2f.1: below 480 px the Tags cell and its head keep an emptied box, hidden with visibility', () => {
  for (const [what, match] of [
    ['the Tags cell', tagsCell],
    ['the Tags head', tagsHead],
  ] as const) {
    expect(
      winner('visibility', NARROW, match)?.value,
      `28 V2f.1: ${what} is visibility: hidden below 480 px, the box kept (as the Instance profiles list folds its columns)`,
    ).toBe('hidden')
    expect(
      winner('width', NARROW, match)?.value,
      `28 V2f.1: ${what} is as wide as nothing below 480 px, so its column does not ask for a width`,
    ).toMatch(/^0(px)?$/)
  }
})

test('28 V2f.1, 28 V2f.5: at 480 px and wider the Tags cell and its head are not hidden', () => {
  for (const [what, match] of [
    ['the Tags cell', tagsCell],
    ['the Tags head', tagsHead],
  ] as const)
    expect(
      winner('visibility', WIDE, match)?.value,
      `28 V2f.5: ${what} is not hidden at 480 px and wider (nothing changes there)`,
    ).not.toBe('hidden')
})

// ── 28 V2f.2: the line breaks between tags first, the Tags cell keeps words ──

test('28 V2f.2: the tags line declares overflow-wrap: anywhere, and no rule that reaches the Tags cell breaks inside a word', () => {
  expect(
    winner('overflow-wrap', NARROW, line)?.value,
    '28 V2f.2: the line of the name cell carries overflow-wrap: anywhere (a rule of its own, so a tag wider than the cell breaks inside itself)',
  ).toBe('anywhere')
  for (const width of [NARROW, WIDE])
    expect(
      winner('overflow-wrap', width, tagsCell)?.value,
      `28 V2f.2: the Tags cell at ${width} px keeps whole words (overflow-wrap: normal): the anywhere of the line is on the line alone`,
    ).toBe('normal')
})

// ── 28 V2f.3: the Used by cell has no minimum width below 480 px ──────────

test('28 V2f.3: below 480 px the Used by cell has no minimum width, and the name cell keeps 8rem or less', () => {
  const minWidth = winner('min-width', NARROW, usedByCell)?.value ?? ''
  expect(
    ['', '0', '0px', '0rem'],
    `28 V2f.3: the Used by cell has no minimum width below 480 px (its winner is "${minWidth}")`,
  ).toContain(minWidth)
  const nameMin = winner('min-width', NARROW, nameCell)?.value ?? ''
  expect(
    ['', '0', '0px', '0rem', '8rem'],
    `28 V2f.3: the name cell keeps 8rem or less below 480 px (its winner is "${nameMin}")`,
  ).toContain(nameMin)
})

test('28 V2f.3: below 480 px the words of the Used by cell may wrap between words: no nowrap, no anywhere', () => {
  expect(
    winner('white-space', NARROW, usedByCell)?.value,
    '28 V2f.3: "No instance profile" and a name wrap between their words, so no rule holds the cell to one line below 480 px',
  ).not.toBe('nowrap')
  expect(
    winner('overflow-wrap', NARROW, usedByCell)?.value,
    '28 V2f.3: the words break at the space between them, never inside a word (overflow-wrap is not anywhere)',
  ).not.toBe('anywhere')
})

// ── 28 V2f.5: at 480 px and wider nothing changes ─────────────────────────

test('28 V2f.5: at 480 px and wider the Used by cell keeps its 8rem minimum and the list keeps its four columns and their wrapping', () => {
  expect(
    winner('min-width', WIDE, usedByCell)?.value,
    '28 V2f.5: the Used by cell keeps min-width 8rem at 480 px and wider, as 28 V2d C leaves it',
  ).toBe('8rem')
  expect(
    winner('white-space', WIDE, tagsCell)?.value ?? '',
    '28 V2f.5: the Tags cell wraps at 480 px and wider (no nowrap)',
  ).not.toBe('nowrap')
})

// ── 28 V2f.6: the round icon button is 2.5rem, in its one rule ────────────

test('28 V2f.6: .ot-add is 2.5rem wide and 2.5rem high in its one rule, so its icon stays in its circle at 200 % text', () => {
  const plain = (p: string) => p === '.ot-add'
  expect(
    winner('width', WIDE, plain)?.value,
    '28 V2f.6: the width of .ot-add is 2.5rem (40 px at 16 px text, so nothing moves at 100 %)',
  ).toBe('2.5rem')
  expect(
    winner('min-height', WIDE, plain)?.value,
    '28 V2f.6: the min-height of .ot-add is 2.5rem',
  ).toBe('2.5rem')
  const sizing = RULES.filter(
    (r) =>
      r.parts.includes('.ot-add') &&
      (prop(r.body, 'width') !== '' || prop(r.body, 'min-height') !== ''),
  )
  expect(
    sizing.map((r) => r.flat),
    '28 V2f.6: the one .ot-add rule carries the size of every round icon button, no second rule for the plain button',
  ).toHaveLength(1)
})
