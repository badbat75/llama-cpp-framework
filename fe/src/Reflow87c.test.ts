// Brief 87, slice 87c (fe/briefs/87-instance-profile-polish.md, 87.22 and 87.26):
// the Common card's link in the GPU card's intro is `button.text-link`, a text
// link with no box of its own, and the one-line GPU summary (`p.gpu-summary`)
// wraps a long id anywhere rather than widening its card. jsdom applies no
// stylesheet, so the file reads index.css as text, the way Reflow87a.test.ts
// does (comments dropped, rules by their selector and body).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

type Rule = { flat: string; body: string; at: number }

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  flat: m[1]!.trim().replace(/\s+/g, ' '),
  body: m[2]!,
  at: m.index ?? 0,
}))

const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = d.slice(i + 1).trim()
  }
  return val
}

const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

const sel = (r: Rule): string[] => r.flat.split(',').map((s) => s.trim())

test('87.22: one rule selects .text-link as a text link: no border, no background, the link colour, underlined, the font of its text, at least 24 px high, no padding', () => {
  const rules = RULES.filter((r) => sel(r).includes('.text-link'))
  expect(rules.length, 'one rule selects .text-link (brief 87.22)').toBe(1)
  const body = rules[0]!.body
  expect(
    ['none', '0'],
    'no border (brief 87.22: a text link, not a button box)',
  ).toContain(norm(prop(body, 'border')))
  expect(['none', 'transparent'], 'no background of its own').toContain(
    norm(prop(body, 'background')),
  )
  // The brief names `--link`, which the sheet does not define: the colour of
  // every link is the `a` rule's `--accent`, so the text link takes that.
  expect(norm(prop(body, 'color')), 'the link colour of the sheet').toBe(
    'var(--accent)',
  )
  expect(
    norm(prop(body, 'text-decoration')),
    'underlined, so the link reads as one in both themes',
  ).toContain('underline')
  expect(norm(prop(body, 'font')), 'the font of the sentence it sits in').toBe(
    'inherit',
  )
  expect(
    norm(prop(body, 'min-height')),
    'the target is at least 24 px high (2.5.8; an inline text target is exempt)',
  ).toBe('24px')
  expect(norm(prop(body, 'padding')), 'no padding').toBe('0')
})

test('87.26: the GPU summary wraps a long id anywhere, and no rule keeps it on one line or sets it a width of its own', () => {
  const rules = RULES.filter((r) => sel(r).includes('.gpu-summary'))
  expect(rules.length, 'one rule selects .gpu-summary').toBe(1)
  const body = rules[0]!.body
  expect(norm(prop(body, 'overflow-wrap')), 'the long id breaks anywhere').toBe(
    'anywhere',
  )
  expect(
    norm(prop(body, 'white-space')),
    'the line is not kept on one line',
  ).not.toBe('nowrap')
  expect(
    prop(body, 'width'),
    'the line sets no width: the card keeps its width',
  ).toBe('')
  const widening = RULES.filter(
    (r) =>
      sel(r).some((s) => s.includes('.gpu-summary')) &&
      norm(prop(r.body, 'white-space')) === 'nowrap',
  )
  expect(widening, 'no rule of the line holds it on one line').toEqual([])
})
