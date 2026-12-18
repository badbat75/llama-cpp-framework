// Brief 120 (fe/briefs/120-folded-follow-ups.md), FU120.1: the Devices rows'
// checkboxes take the GPU rows' centring rule. The stylesheet is read as text
// (jsdom lays nothing out); the measurement is the UX probe `choice-centred`.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
const rules = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  sels: m[1]!.split(',').map((s) => s.replace(/\s+/g, ' ').trim()),
  body: m[2]!,
}))
const val = (body: string, p: string) =>
  new RegExp(`(?:^|[;\\s])${p}\\s*:\\s*([^;]+)`).exec(body)?.[1]?.trim()

test('120 FU120.1: a rule for the checkbox of a .devices-rows row carries font: inherit and margin-top: calc((1lh - 1.5rem) / 2)', () => {
  const hit = rules.filter((r) =>
    r.sels.some((s) => /devices-rows/.test(s) && /\binput\b/.test(s)),
  )
  expect(hit.length, 'a rule for the input of a Devices row').toBeGreaterThan(0)
  const body = hit.map((r) => r.body).join(';')
  expect(val(body, 'font')).toBe('inherit')
  expect(val(body, 'margin-top')?.replace(/\s+/g, ' ')).toBe(
    'calc((1lh - 1.5rem) / 2)',
  )
})

test('120 FU120.1: the Devices row label keeps align-items: flex-start, so the box sits on the first line', () => {
  const hit = rules.filter((r) =>
    r.sels.includes('.check-list.devices-rows > li > .check'),
  )
  expect(hit.map((r) => val(r.body, 'align-items'))).toContain('flex-start')
})
