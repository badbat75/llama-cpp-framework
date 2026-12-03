// fe/src/HfWaitSheet33.test.ts: brief 33 section 6, E2.16 (the Waiting panel's
// box and the code row), pinned as text of index.css the way Reflow.test.ts
// reads it. The breaks and the 320 px centring are the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { expect, test } from 'vitest'

const CSS = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')

/** The declarations of the top-level rule whose selector is exactly `selector`. */
function rule(selector: string): string {
  const escaped = selector.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')
  const m = CSS.match(new RegExp(`(^|\\n)${escaped}\\s*\\{([^}]*)\\}`))
  return m?.[2] ?? ''
}

test('33 E2.16: .hf-wait is the bordered box: border, radius, padding and the margin above', () => {
  const box = rule('.hf-wait')
  expect(box, 'the box rule exists').not.toBe('')
  expect(box).toMatch(/border:\s*var\(--border-w\)\s+solid\s+var\(--control\)/)
  expect(box).toMatch(/border-radius:\s*var\(--radius-card\)/)
  expect(box).toMatch(/padding:\s*var\(--space-4\)/)
  expect(box).toMatch(/margin-top:\s*var\(--space-3\)/)
})

test('33 E2.16: the panel title has no margin above, and its steps are --space-2 apart', () => {
  expect(rule('.hf-wait h3')).toMatch(/margin-top:\s*0/)
  expect(rule('.hf-wait li')).toMatch(/var\(--space-2\)/)
})

test('33 E2.16: span.hf-code is a flex row centred across, with gap --space-2; the code may shrink and wrap', () => {
  const row = rule('.hf-code')
  expect(row).toMatch(/display:\s*flex/)
  expect(row).toMatch(/align-items:\s*center/)
  expect(row).toMatch(/gap:\s*var\(--space-2\)/)
  const code = rule('.hf-code strong')
  expect(code).toMatch(/min-width:\s*0/)
  expect(code).toMatch(/overflow-wrap:\s*anywhere/)
})

test('33 E2.18: the Copy button of the code row has no margin above, so its centre sits on the code’s', () => {
  expect(rule('.hf-code > .ot-add')).toMatch(/margin-top:\s*0/)
})

test('33 E2.18: the steps list of the panel keeps 1.5rem of inline-start padding, so the address stays on one line at 320 px', () => {
  expect(rule('.hf-wait ol')).toMatch(/padding-inline-start:\s*1\.5rem/)
})

test('33 E5: a non-empty status line of the account section sets the paragraph after it apart by --space-2 above', () => {
  expect(rule('.hf-account > .boot-status:not(:empty) + p')).toMatch(
    /margin-top:\s*var\(--space-2\)/,
  )
})

test('33 E3.5: .hf-gated stacks its two links in a column, from the start, --space-2 apart, with a --space-2 margin above and none beside', () => {
  const line = rule('.hf-gated')
  expect(line, 'the rule exists').not.toBe('')
  expect(line).toMatch(/display:\s*flex/)
  expect(line).toMatch(/flex-direction:\s*column/)
  expect(line).toMatch(/align-items:\s*flex-start/)
  expect(line).toMatch(/gap:\s*var\(--space-2\)/)
  expect(line).toMatch(/margin:\s*var\(--space-2\)\s+0\s+0/)
})
