// fe/src/LogScreen71c.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), the design fix LG71c (coordinator,
// 2026-12-12): at 320 px the filter hint ("Any part of a line...") sits under
// the Download button, so it reads as Download's hint, because the review of
// LG.5 put the hint under the toolbar row. Below 45em the hint goes back
// inside .logs-filter, the filter's own wrapper, under its input; at 45em and
// above it keeps its place under the row: the wide layout does not change. A
// markup move cannot be a media query in jsdom, so the pins are two: the hint
// is a DOM descendant of .logs-filter (one DOM, every width), and the sheet,
// read as text (jsdom applies none), carries a 45em media rule that places
// it, so the wide layout keeps it under the row by grid area. Where the words
// land at 320 and 1280 px is geometry: the UX check, unproven here.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { EN, fakeBff, reply, startAt } from './test/bff.ts'

const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** Every `@media` block conditioned on a 45em width, with its direction. */
function blocks45em(): { dir: 'min' | 'max'; body: string }[] {
  const out: { dir: 'min' | 'max'; body: string }[] = []
  const re = /@media\s*\(\s*(min|max)-width\s*:\s*45em\s*\)[^{]*\{/g
  for (let m = re.exec(SHEET); m !== null; m = re.exec(SHEET)) {
    let depth = 1
    let i = m.index + m[0].length
    const from = i
    while (i < SHEET.length && depth > 0) {
      if (SHEET[i] === '{') depth += 1
      else if (SHEET[i] === '}') depth -= 1
      i += 1
    }
    out.push({ dir: m[1] as 'min' | 'max', body: SHEET.slice(from, i - 1) })
  }
  return out
}

/** The rules of one block: its selector list and its declarations. */
function rulesIn(text: string): { sel: string; body: string }[] {
  return [...text.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
    sel: m[1]!.replace(/\s+/g, ' ').trim(),
    body: m[2]!,
  }))
}

/** The rules whose selector names the filter hint and whose body places it
 * by grid area: a grid-area, grid-row or grid-column declaration. */
const placesHintByGrid = (rules: { sel: string; body: string }[]) =>
  rules.some(
    (r) =>
      r.sel.includes('.logs-filter-hint') &&
      /(^|[;\s])(grid-area|grid-row|grid-column)\s*:/.test(r.body),
  )

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** Opens the manager log with one line: the tail answered, the filter there
 * (71 LG.13), and the download answered should it be pressed. */
async function openManagerLog() {
  startAt('#/logs/manager')
  const inner = fakeBff({}).fetch
  vi.stubGlobal(
    'fetch',
    vi.fn<typeof globalThis.fetch>((input, init) => {
      const url =
        input instanceof Request
          ? input.url
          : String(input instanceof URL ? input.href : input)
      const path = url.replace(/^https?:\/\/[^/]+/, '')
      if (!path.startsWith('/api/logs/')) return inner(input, init)
      if (path.includes('/download')) return Promise.resolve(reply(200, ''))
      return Promise.resolve(
        reply(200, {
          lines: [{ time: '2026-12-11T09:30:01Z', text: 'a line' }],
          cursor: 'c1',
          truncated: false,
        }),
      )
    }),
  )
  render(<App />)
  await screen.findByRole('button', { name: EN['session-sign-out'] })
  await screen.findByRole('searchbox')
  return within(screen.getByRole('main'))
}

test('LG71c: the filter hint is one DOM descendant of .logs-filter, after its input (every width)', async () => {
  await openManagerLog()
  const filter = document.querySelector('.logs-filter')
  expect(filter, 'the filter wrapper is there').not.toBeNull()
  const hints = document.querySelectorAll('.logs-filter-hint')
  expect(
    hints.length,
    'the hint is on the page once: moved into the filter, not copied',
  ).toBe(1)
  const hint = hints[0]!
  expect(
    filter!.contains(hint),
    'the hint is a DOM descendant of .logs-filter, the filter wrapper',
  ).toBe(true)
  const input = filter!.querySelector<HTMLInputElement>('#logs-filter')
  expect(input, 'the field is inside the filter').not.toBeNull()
  expect(
    input!.compareDocumentPosition(hint) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the hint comes after the field, under its input',
  ).toBeTruthy()
  expect(
    filter!.querySelector('.logs-filter-row')!.contains(hint),
    'not inside the field row: under the input, not a sibling of it there',
  ).toBe(false)
  expect(
    input!.getAttribute('aria-describedby'),
    'the field still describes itself with the hint',
  ).toBe('logs-filter-hint')
})

test('LG71c: the sheet places the hint by grid area in a 45em media rule, keeping it under the toolbar row at wide widths', () => {
  const blocks = blocks45em()
  const wide = blocks
    .filter((b) => b.dir === 'min')
    .flatMap((b) => rulesIn(b.body))
  const narrow = blocks
    .filter((b) => b.dir === 'max')
    .flatMap((b) => rulesIn(b.body))
  // Two shapes, one effect: a min-width block places the hint by grid area
  // (the base sheet lets it flow inside the filter below 45em), or the
  // sheet's own rules place it for the wide layout and a max-width block
  // hands it back to the filter's flow below 45em.
  expect(
    placesHintByGrid(wide) ||
      (placesHintByGrid(rulesIn(SHEET)) &&
        narrow.some(
          (r) =>
            r.sel.includes('.logs-filter-hint') ||
            r.sel.includes('.logs-filter'),
        )),
    'a rule inside a 45em media block places .logs-filter-hint by grid area, or a wide-placed hint has a max-width 45em rule answering it',
  ).toBe(true)
})
