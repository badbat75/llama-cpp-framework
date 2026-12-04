// Brief 38, slice 38F, the designer's review (38 F.11 made exact): the spacing
// rules of the Assets card's pickers, read as stylesheet text (jsdom draws no
// boxes; the measured half is the UX check's `picker-spacing` probe). The
// reader is a small local copy of HfSearchCss38.test.ts's.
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

/** No margin on the block axis: `margin: 0`, `margin-block: 0`, or both sides. */
const noMargin = (body: string, side: 'top' | 'bottom' | 'both'): boolean => {
  const zero = (v: string) => /^0(px)?$/.test(v)
  const m = prop(body, 'margin')
  const mb = prop(body, 'margin-block')
  if (zero(m) || zero(mb)) return true
  const t = zero(prop(body, 'margin-top')) || /^0 /.test(m) || /^0 /.test(mb)
  const b = zero(prop(body, 'margin-bottom'))
  return side === 'top' ? t : side === 'bottom' ? b : t && b
}

test('38 F.11: in the Assets card an empty status line has no block margin and is never display: none', () => {
  const rules = TOP.filter(
    (r) =>
      /\.save-status/.test(r.sel) &&
      /:empty/.test(r.sel) &&
      /#model-profile-assets-body|\.assets-card/.test(r.sel),
  )
  expect(
    rules.length,
    'a rule for an empty .save-status in the Assets card',
  ).toBeGreaterThan(0)
  expect(rules.some((r) => noMargin(r.body, 'both'))).toBe(true)
  for (const r of rules) expect(prop(r.body, 'display'), r.sel).not.toBe('none')
})

test('38 F.11: a muted note that is the field after-block line (div.field > div > p.muted) has no bottom margin', () => {
  const rules = TOP.filter((r) =>
    r.sel
      .split(',')
      .some((part) =>
        /(^|\s)(div)?\.field > div > p\.muted$/.test(part.trim()),
      ),
  )
  expect(rules.length, 'a rule for div.field > div > p.muted').toBeGreaterThan(
    0,
  )
  expect(rules.some((r) => noMargin(r.body, 'bottom'))).toBe(true)
})
