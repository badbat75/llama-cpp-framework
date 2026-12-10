// fe/src/SettingsGatewayKeys61c.test.tsx
// Brief 61 (fe/briefs/61-gateway-keys.md), slice GK2c: the amendment at the end
// of the brief (GK.15 to GK.17), the GK2b review's polish. "61 GK.n" is the
// brief's criterion n. The panel's DOM (GK.16) is read here; the GK.11 pins it
// amends are in SettingsGatewayKeys61b.test.tsx. The sheet (GK.15 and GK.17,
// and the icon-gap selector of GK.16) is read as text, the way Reflow.test.ts
// and HearthTokens.test.ts read it: a small local copy of their reader, since
// those files export no helper. Geometry (the wrap, the box at 320 px) is the
// UX check's, not jsdom's.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
} from './test/bff.ts'

const HASH = '#/settings/gateway'

const LAPTOP = {
  id: '3f2a9c01',
  name: 'laptop',
  created: 1765378800,
  createdBy: 'emiliano',
}
const OPENCODE = {
  id: '0b71de44',
  name: 'opencode',
  created: 1765271520,
  createdBy: 'anna',
}
const TWO = { keys: [LAPTOP, OPENCODE] }
const NEW_ID = '5c0ffee1'
const NEW_NAME = 'tablet'
const SECRET = `pai_${NEW_ID}_${'ab'.repeat(32)}`
const CREATED = { id: NEW_ID, key: SECRET }

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app signed in, then the Gateway page with its list read. */
async function listed(options: BffOptions = {}) {
  const bff = fakeBff({
    settings: SETTINGS,
    gatewayKeys: () => reply(200, TWO),
    ...options,
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  return { bff, main }
}

/** Opens the form, types the name and presses Create. */
function createKey(main: HTMLElement, name: string) {
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  const form = main.querySelector<HTMLElement>('form')!
  expect(form, 'the New API key form is open').not.toBeNull()
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('gateway-key-name') }),
    { target: { value: name } },
  )
  return within(form).getByRole('button', { name: en('create-button') })
}

/** The panel once a create answered 201 with the key. */
async function madeOf(main: HTMLElement) {
  fireEvent.click(createKey(main, NEW_NAME))
  return within(main).findByRole('group', {
    name: en('gateway-key-made-title', NEW_NAME),
  })
}

const copyOf = (main: HTMLElement): HTMLButtonElement =>
  within(main).getByRole('button', {
    name: en('gateway-key-copy'),
  }) as HTMLButtonElement

const keyTextOf = (main: HTMLElement): HTMLElement =>
  main.querySelector<HTMLElement>('span#gateway-key-text')!

// ── Stylesheet reader (as Reflow.test.ts reads it) ─────────────────────

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

type Rule = { sel: string; body: string; at: number; depth: number }

// The nesting level at an offset: 0 at the top level.
const depthAt = (upto: number): number => {
  const head = CSS.slice(0, upto)
  return (head.match(/\{/g) ?? []).length - (head.match(/\}/g) ?? []).length
}

const RULES: Rule[] = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sel: norm(m[1]),
  body: m[2],
  at: m.index ?? 0,
  depth: depthAt(m.index ?? 0),
}))

const TOP = RULES.filter((r) => r.depth === 0)

// The value of a declaration; the last one when a block repeats the property.
const prop = (body: string, name: string): string => {
  let val = ''
  for (const d of body.split(';')) {
    const i = d.indexOf(':')
    if (i >= 0 && d.slice(0, i).trim() === name) val = norm(d.slice(i + 1))
  }
  return val
}

// The @media block whose header matches, its body and its offsets; an empty
// block at -1 when the sheet has no such block (so a guard still reads the sheet).
function mediaBlock(header: RegExp): {
  start: number
  end: number
  body: string
} {
  const m = header.exec(CSS)
  if (!m) return { start: -1, end: -1, body: '' }
  const open = CSS.indexOf('{', m.index + m[0].length)
  let level = 0
  for (let i = open; i < CSS.length; i++) {
    if (CSS[i] === '{') level++
    else if (CSS[i] === '}' && --level === 0)
      return { start: m.index, end: i, body: CSS.slice(open + 1, i) }
  }
  throw new Error(`the @media block with the header ${header} is not closed`)
}

const rulesIn = (body: string): Rule[] =>
  [...body.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sel: norm(m[1]),
    body: m[2],
    at: 0,
    depth: 1,
  }))

const selectorParts = (r: Rule): string[] => r.sel.split(',').map(norm)

const GK15_QUERY =
  /@media\s*\(\s*min-width:\s*18em\s*\)\s*and\s*\(\s*max-width:\s*44\.99875em\s*\)/

// ── GK.15: the created line's moment stays whole where it fits ──────────

test('61 GK.15: the created line time is white-space nowrap inside the 18em to 44.99875em block', () => {
  const block = mediaBlock(GK15_QUERY)
  const hits = rulesIn(block.body).filter(
    (r) => r.sel === '.gateway-keys td:first-child .gateway-keys-created time',
  )
  expect(hits.length, 'one rule for the created time in the block').toBe(1)
  expect(prop(hits[0].body, 'white-space')).toBe('nowrap')
})

test('61 GK.15: no rule outside that block sets nowrap on the created line (it wraps everywhere else)', () => {
  const block = mediaBlock(GK15_QUERY)
  const outside = RULES.filter(
    (r) =>
      r.sel.includes('gateway-keys-created') &&
      /white-space\s*:\s*nowrap/.test(r.body) &&
      (r.at < block.start || r.at > block.end),
  )
  expect(outside.map((r) => r.sel)).toEqual([])
})

// ── GK.16: the panel's actions ──────────────────────────────────────────

test('61 GK.16: the panel has one save-actions row after the key, holding Copy then Done', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  const panel = await madeOf(main)
  const rows = panel.querySelectorAll('.save-actions')
  expect(rows.length, 'one row of actions in the panel').toBe(1)
  const row = rows[0] as HTMLElement
  const key = keyTextOf(main)
  expect(
    key.compareDocumentPosition(row) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the row follows the key',
  ).toBeTruthy()
  expect(
    within(row)
      .getAllByRole('button')
      .map((b) => b.id),
    'Copy first, then Done',
  ).toEqual(['gateway-key-copy', 'gateway-key-done'])
})

test('61 GK.16: the panel has no field-control row left over from the key', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  const panel = await madeOf(main)
  expect(panel.querySelector('.field-control')).toBeNull()
})

test('61 GK.16: Copy has the copy icon as a direct child', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  expect(
    copyOf(main).querySelector(':scope > .icon'),
    'the copy icon',
  ).not.toBeNull()
})

test('61 GK.16: Copy is named by its visible text alone, with no visually hidden span', async () => {
  const { main } = await listed({ gatewayKeyCreate: () => reply(201, CREATED) })
  await madeOf(main)
  const copy = copyOf(main)
  expect(copy.textContent?.trim()).toBe(en('gateway-key-copy'))
  expect(copy.querySelector('.visually-hidden')).toBeNull()
})

test('61 GK.16: the icon gap selector .save-actions > button:has(> .icon) joins the button-icon rule, with no rule of its own', () => {
  const owners = RULES.filter((r) =>
    selectorParts(r).includes('.save-actions > button:has(> .icon)'),
  )
  expect(owners.length, 'exactly one rule names the selector').toBe(1)
  expect(selectorParts(owners[0])).toContain('.dialog-wide button:has(> .icon)')
})

// ── GK.17: the key boxed as a read-only value ───────────────────────────

const keyTextRule = (): Rule => {
  const hits = TOP.filter((r) => r.sel === '.gateway-key-text')
  expect(hits.length, 'one top-level .gateway-key-text rule').toBe(1)
  return hits[0]
}

test('61 GK.17: .gateway-key-text is display: block', () => {
  expect(prop(keyTextRule().body, 'display')).toBe('block')
})

test('61 GK.17: .gateway-key-text fills with --surface', () => {
  const body = keyTextRule().body
  const fill = prop(body, 'background') || prop(body, 'background-color')
  expect(fill).toBe('var(--surface)')
})

test('61 GK.17: .gateway-key-text has the field border, var(--border-w) solid var(--control)', () => {
  expect(prop(keyTextRule().body, 'border')).toBe(
    'var(--border-w) solid var(--control)',
  )
})

test('61 GK.17: .gateway-key-text has the --radius corners', () => {
  expect(prop(keyTextRule().body, 'border-radius')).toBe('var(--radius)')
})

test('61 GK.17: .gateway-key-text pads by --space-2', () => {
  expect(prop(keyTextRule().body, 'padding')).toBe('var(--space-2)')
})

test('61 GK.17: .gateway-key-text keeps min-width: 0 and overflow-wrap: anywhere (guard)', () => {
  const body = keyTextRule().body
  expect(prop(body, 'min-width')).toBe('0')
  expect(prop(body, 'overflow-wrap')).toBe('anywhere')
})

test('61 GK.18: .gateway-key-text has margin-block-end: var(--space-3)', () => {
  expect(prop(keyTextRule().body, 'margin-block-end')).toBe('var(--space-3)')
})
