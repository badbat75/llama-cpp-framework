// Brief 107a (fe/briefs/107-strata-web-polish.md) criteria 107.1 to 107.4 and 107.6: the
// prepare card has one left edge and its writes sentence reads as prose. jsdom draws no
// boxes and applies no sheet: the layout is pinned as sheet text (as
// StrataPrepareCard106a.test.tsx does) and by the markup; the measured geometry is the UX
// probe `prepare-card-geometry` (107.6). Names: `107 107.n:`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cleanup, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import strings from './strings/en_US.json'
import { EN, en, stubDialog } from './test/bff.ts'
import { fileSize } from './ModelSource.tsx'
import { addCard, build, scanBody } from './test/prepare99.tsx'

let dialogs: ReturnType<typeof stubDialog>
beforeEach(() => {
  dialogs = stubDialog()
})
afterEach(() => {
  cleanup()
  dialogs.restore()
})

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
type Rule = { sel: string; body: string }
const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sel: m[1]!.replace(/\s+/g, ' ').trim(),
  body: m[2]!.replace(/\s+/g, ' ').trim(),
}))
const decl = (body: string, name: string): string => {
  let v = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) v = d.slice(i + 1).trim()
  }
  return v
}
const parts = (r: Rule) => r.sel.split(',').map((s) => s.trim())
const card = (main: HTMLElement) =>
  main.querySelector('.strata-prepare') as HTMLElement
const SCANNED = en('prepare-scanned', 'Qwen 3 27B')

/** The paragraph of the card that holds the writes sentence(s). */
async function writesParagraph(whats: string[], bytes: number | null = 1000) {
  const { main } = await addCard({
    strataScan: () =>
      scanBody([
        build({
          prepared: whats.map((what, i) => ({ what, name: `f${i}`, bytes })),
        }),
      ]),
  })
  await within(main).findByText(SCANNED)
  const p = [...card(main).querySelectorAll('p')].find((x) =>
    x.textContent?.includes('Strata makes'),
  )
  return { main, p }
}

// ── 107.1: one left edge ────────────────────────────────────────────────

test('107 107.1: a scoped rule makes every field of the card one column, beating the 720 px grid', () => {
  const rule = RULES.find((r) => parts(r).includes('.strata-prepare .field'))
  expect(rule, 'a rule for .strata-prepare .field').toBeDefined()
  expect(decl(rule!.body, 'grid-template-columns')).toBe('minmax(0, 1fr)')
})

test('107 107.1: the name field keeps its label before its input in the same field', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  await within(main).findByText(SCANNED)
  const input = within(main).getByLabelText(en('prepare-name'))
  const label = card(main).querySelector(`label[for="${input.id}"]`)!
  expect(
    label.compareDocumentPosition(input) & Node.DOCUMENT_POSITION_FOLLOWING,
  ).toBeTruthy()
})

test('107 107.1 (coder rule): every child of a card field takes the one column, whatever the wide-screen rule says', () => {
  const rule = RULES.find((r) =>
    parts(r).includes('.strata-prepare .field > *'),
  )
  expect(rule, 'a rule for .strata-prepare .field > *').toBeDefined()
  expect(decl(rule!.body, 'grid-column')).toBe('1')
})

test("107 107.1 (coder rule): the card's button bar sits on the card's left edge as a box, with no margin-left", () => {
  const rule = RULES.find((r) =>
    parts(r).includes('.strata-prepare .save-actions'),
  )
  expect(rule, 'a rule for .strata-prepare .save-actions').toBeDefined()
  expect(decl(rule!.body, 'margin-left')).toBe('0')
})

test('107 107.1 (coder rule): the build radios of the fieldset take no browser margin, so they sit on the card edge', () => {
  const rule = RULES.find((r) =>
    parts(r).includes(".strata-prepare fieldset input[type='radio']"),
  )
  expect(rule, 'a rule for the fieldset radios').toBeDefined()
  expect(decl(rule!.body, 'margin')).toBe('0')
})

test("107 107.1 (designer): the card's fields carry no padding of their own, so the card's gap is the only spacing between them", () => {
  const rule = RULES.find((r) => parts(r).includes('.strata-prepare .field'))
  expect(rule, 'a rule for .strata-prepare .field').toBeDefined()
  expect(decl(rule!.body, 'padding')).toBe('0')
})

// ── 107.2: the switch's hint under its label ────────────────────────────

test('107 107.2: the hint of a switch is a full-row, shrinkable, wrapping paragraph of the control column', () => {
  const rule = RULES.find((r) =>
    parts(r).some(
      (s) => s.includes('.strata-prepare') && /\.field-control\b.*\bp$/.test(s),
    ),
  )
  expect(rule, 'a scoped rule for the hint paragraph').toBeDefined()
  expect(decl(rule!.body, 'flex-basis')).toBe('100%')
  expect(decl(rule!.body, 'min-width')).toBe('0')
  expect(decl(rule!.body, 'overflow-wrap')).toBe('anywhere')
})

test('107 107.2: each switch field holds the label then its hint, the hint a muted p of the control column', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build()]),
  })
  await within(main).findByText(SCANNED)
  const switches = within(card(main)).getAllByRole('switch')
  expect(switches).toHaveLength(2)
  for (const sw of switches) {
    const control = sw.closest('.field-control')!
    const label = sw.closest('label')!
    const hint = document.getElementById(sw.getAttribute('aria-describedby')!)!
    expect(hint.tagName).toBe('P')
    expect(hint.parentElement).toBe(control)
    expect(label.nextElementSibling).toBe(hint)
    expect(hint.classList.contains('muted')).toBe(true)
  }
})

// ── 107.3: the writes sentence ──────────────────────────────────────────

test('107 107.3: one item reads "Strata makes this file from it: {what}." after the size sentence', async () => {
  const { p } = await writesParagraph(['model view for the engine'])
  expect(p, 'the writes paragraph').toBeDefined()
  expect(p!.textContent).toBe(
    `${en('prepare-writes', fileSize(1000))} Strata makes this file from it: model view for the engine.`,
  )
  expect(p!.classList.contains('muted')).toBe(true)
  expect(p!.getAttribute('role')).toBeNull()
  expect(p!.getAttribute('aria-live')).toBeNull()
})

test('107 107.3: two items are joined with "and", as Strata sends them', async () => {
  const { p } = await writesParagraph(['trunk view', 'draft view'])
  expect(p!.textContent).toContain(
    'Strata makes these files from it: trunk view and draft view.',
  )
})

test('107 107.3: three items are a serial list: "a, b, and c"', async () => {
  const { p } = await writesParagraph(['trunk view', 'draft view', 'Pack'])
  expect(p!.textContent).toContain(
    'Strata makes these files from it: trunk view, draft view, and Pack.',
  )
})

test('107 107.3: with no size known the paragraph holds the new sentence alone', async () => {
  const { p } = await writesParagraph(['trunk view', 'draft view'], null)
  expect(p!.textContent).toBe(
    'Strata makes these files from it: trunk view and draft view.',
  )
})

test('107 107.3: no items and a size draws the size sentence without any "makes" sentence', async () => {
  const { main } = await addCard({
    strataScan: () => scanBody([build({ prepared: [] })]),
  })
  await within(main).findByText(SCANNED)
  expect(within(main).getByLabelText(en('prepare-name'))).toBeDefined()
  expect(card(main).textContent).not.toContain('Strata makes')
})

test('107 107.3: the key words come from the strings, one item or many (control: the mirror holds both)', () => {
  expect(EN['prepare-writes-what']).toBe(
    'Strata makes these files from it: {0}.',
  )
  expect(EN['prepare-writes-what-one']).toBe(
    'Strata makes this file from it: {0}.',
  )
})

// ── 107.4: strings ──────────────────────────────────────────────────────

test('107 107.4: the strings file holds the two writes sentences with the brief words, the size sentence unchanged', () => {
  const file = strings as Record<string, string>
  expect(file['prepare-writes-what']).toBe(
    'Strata makes these files from it: {0}.',
  )
  expect(file['prepare-writes-what-one']).toBe(
    'Strata makes this file from it: {0}.',
  )
  expect(file['prepare-writes']).toBe(
    "About {0} will be written to this node's models folder for Strata.",
  )
})

// ── 107.6: the UX check ─────────────────────────────────────────────────

const CHECK = readFileSync(
  join(import.meta.dirname, '..', 'ux', 'check.js'),
  'utf8',
)
const probe = CHECK.slice(
  CHECK.indexOf('async function prepareCardGeometry'),
  CHECK.indexOf('const PROBES = {'),
)
const state = (name: string) => {
  const at = CHECK.indexOf(`name: '${name}',`)
  expect(at, `state ${name}`).toBeGreaterThan(0)
  return CHECK.slice(at, CHECK.indexOf('\n  },', at))
}

test('107 107.6: the probe measures the left edge of each direct child against the card content box (107.1)', () => {
  expect(probe).toContain('107.1')
  expect(probe).toMatch(/paddingLeft|content-box|contentLeft/)
})

test('107 107.6: the probe measures the hint below its label in each switch field (107.2)', () => {
  expect(probe).toContain('107.2')
  expect(probe).toContain('switch')
})

test('107 107.6: prepare-add-ready waits for the writes sentence from the key, with the optional chain', () => {
  expect(state('prepare-add-ready')).toContain(
    "S['prepare-writes-what']?.split('{0}')[0]",
  )
})

test.each([
  'prepare-add-ready',
  'prepare-add-missing',
  'prepare-add-two',
  'prepare-model-page',
])('107 107.6: %s runs the card geometry probe', (name) => {
  expect(state(name)).toContain("probe: 'prepare-card-geometry'")
})
