// Brief 87, slice 87d (fe/briefs/87-instance-profile-polish.md, 87.27 and
// 87.28): the copy settings panel of the instance profile's model entry page
// (`.entry-copy-panel`) has the look of the Download panel (`.download-panel`)
// and a select of its own width. jsdom applies no stylesheet, so this file reads
// index.css as text, the way Reflow87c.test.ts does (comments dropped, rules by
// their selector and body). The Download panel's values are read from its rule,
// not typed here, so the two panels cannot drift apart silently.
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

/** The one top-level rule that selects `selector` exactly. */
function ruleOf(selector: string): Rule {
  const rules = RULES.filter((r) => sel(r).includes(selector))
  expect(rules.length, `one rule selects ${selector}`).toBe(1)
  return rules[0]!
}

test('87.27: the panel takes the Download panel look: the surface, the transparent edge, the card radius and the padding of .download-panel', () => {
  const download = ruleOf('.download-panel').body
  const panel = ruleOf('.entry-copy-panel').body
  for (const name of ['background', 'border', 'border-radius', 'padding']) {
    expect(
      norm(prop(download, name)),
      `the Download panel declares ${name}, the value the copy panel takes`,
    ).not.toBe('')
    expect(
      norm(prop(panel, name)),
      `${name}: the same as .download-panel (87.27)`,
    ).toBe(norm(prop(download, name)))
  }
})

test('87.27: the panel is a lifted box: the card shadow token, the same as .card', () => {
  const card = norm(prop(ruleOf('.card').body, 'box-shadow'))
  expect(card, 'the card is lifted by the shadow token').toBe('var(--shadow)')
  expect(
    norm(prop(ruleOf('.entry-copy-panel').body, 'box-shadow')),
    'box-shadow: the card shadow, as the lifted boxes (87.27)',
  ).toBe(card)
})

test('87.27: the panel spaces itself as the Download panel does, and its position and max-width are the page panel values, not the table cell values of the confirm group', () => {
  const panel = ruleOf('.entry-copy-panel')
  expect(
    norm(prop(panel.body, 'margin-top')),
    'the margin above the panel is one step of space (87.27)',
  ).toBe('var(--space-3)')
  expect(
    norm(prop(panel.body, 'min-width')),
    'the grid or flex parent may shrink it below its content (87.27)',
  ).toBe('0')
  expect(
    norm(prop(panel.body, 'position')),
    'the page holds the panel, so it is not the table cell sticky of .confirm-group (87.27)',
  ).toBe('static')
  expect(
    norm(prop(panel.body, 'max-width')),
    'no cap of the table cell (100cqi) applies to the panel (87.27)',
  ).toBe('none')
  expect(
    panel.at,
    'the panel rule comes after .confirm-group, so its position and max-width win at equal specificity (87.27)',
  ).toBeGreaterThan(ruleOf('.confirm-group').at)
})

test('87.27: the children are spaced as the Download panel spaces its children, and its heading takes no top margin', () => {
  const download = ruleOf('.download-panel > * + *').body
  expect(
    norm(prop(download, 'margin-top')),
    'the Download panel spaces its children (the reference value)',
  ).not.toBe('')
  expect(
    norm(prop(ruleOf('.entry-copy-panel > * + *').body, 'margin-top')),
    'the children of the copy panel keep the same step (87.27)',
  ).toBe(norm(prop(download, 'margin-top')))
  expect(
    norm(prop(ruleOf('.entry-copy-panel > h3').body, 'margin-top')),
    'the h3 takes no top margin: the panel padding places it (87.27)',
  ).toBe('0')
})

// The ancestors of the copy panel's select, read from CopyControl in
// InstanceProfileModelEntry.tsx: section > div.confirm-group.entry-copy-panel >
// div.field > div.field-control > select. A rule reaches the select only when
// every class it names is one of these, so `.dialog-wide select` (the select of
// a dialog, which the panel is not in) does not count.
const PANEL_CLASSES = [
  'confirm-group',
  'entry-copy-panel',
  'field',
  'field-control',
]
const PANEL_TAGS = ['section', 'div', 'form', 'fieldset', 'main']

/** Whether a selector can match the copy panel's select (a conservative read:
 * a selector using a combinator or pseudo this reads as a plain chain counts). */
function reachesPanelSelect(selector: string): boolean {
  const s = selector.trim()
  if (/[+~(]/.test(s)) return true
  const tokens = s.replace(/\s*>\s*/g, ' > ').split(/\s+/)
  const last = tokens.pop() ?? ''
  if (!/^select(\[[^\]]*\]|:[\w-]+)*$/.test(last)) return false
  let parentOnly = false
  for (let i = tokens.length - 1; i >= 0; i--) {
    const t = tokens[i]!
    if (t === '>') {
      parentOnly = true
      continue
    }
    if (/[[:]/.test(t)) return true
    const tag = /^[a-z]+/.exec(t)?.[0]
    if (tag !== undefined && !PANEL_TAGS.includes(tag)) return false
    const classes = [...t.matchAll(/\.([\w-]+)/g)].map((m) => m[1]!)
    if (!classes.every((c) => PANEL_CLASSES.includes(c))) return false
    if (parentOnly) {
      if (!classes.includes('field-control')) return false
      parentOnly = false
    }
  }
  return true
}

test('87.28: the select of the copy panel is min(16rem, 100%) wide at least, and no later rule that reaches it sets its min-width', () => {
  const select = ruleOf('.entry-copy-panel select')
  expect(
    norm(prop(select.body, 'min-width')),
    'a select named a is not a 3-character box, and it never exceeds the panel (87.28)',
  ).toBe('min(16rem, 100%)')
  const later = RULES.filter(
    (r) =>
      r.at > select.at &&
      sel(r).some(reachesPanelSelect) &&
      prop(r.body, 'min-width') !== '',
  ).map((r) => r.flat)
  expect(
    later,
    'no later rule that can match the copy panel select sets a min-width on it (87.28)',
  ).toEqual([])
})
