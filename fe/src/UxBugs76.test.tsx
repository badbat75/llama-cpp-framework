// fe/src/UxBugs76.test.tsx
// Brief 76 (fe/briefs/76-ux-bugs.md), criteria `76 UB.1`, `UB.3`, `UB.5`.
// UB.2, UB.4 and UB.7 are probes of the UX check (a real browser draws the
// boxes); jsdom draws none and applies no sheet, so the sheet is read as
// text. UB.6's filter is pinned behaviourally in UxBugs76c.test.tsx (UB76c):
// the decision lives in the pure fe/ux/obscured.js, fed axe-shaped nodes.
// The old grep of problems()'s text stayed green through the defect it was
// meant to catch (axe's targets are arrays, the grep never could see that).
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { act, cleanup, render, screen, within } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  INTERFACES,
  reply,
  serverProfileDoc,
  startAt,
} from './test/bff.ts'

const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

/** The declarations of the sheet's rules whose selector list holds `selector`. */
function declsOf(selector: string): string {
  const out: string[] = []
  for (const m of SHEET.matchAll(/(?<=^|[};])\s*([^{}@;]+)\{([^{}]*)\}/g)) {
    const sels = m[1]!.split(',').map((s) => s.trim().replace(/\s+/g, ' '))
    if (sels.includes(selector)) out.push(m[2]!)
  }
  return out.join('\n')
}
const declared = (body: string, name: string, value: string) =>
  new RegExp(`(^|[;\\s])${name}\\s*:\\s*${value}\\s*(;|$)`).test(body)

beforeEach(() => {
  startAt('#/profiles/server/default')
})

afterEach(async () => {
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

test('76 UB.1: the Bootstrap interface row line breaks after each . and : (wbr), its text and the description link unchanged', async () => {
  const text = '192.168.50.210, fd12:3456:789a:1::abcd'
  fakeBff({
    serverProfile: () =>
      reply(200, serverProfileDoc({ NcclSocketIfname: 'eno1' })),
    interfaces: () =>
      reply(200, [
        INTERFACES[0],
        {
          name: 'eno1',
          up: true,
          loopback: false,
          addresses: [
            { ip: '192.168.50.210', scope: 'private' },
            { ip: 'fd12:3456:789a:1::abcd', scope: 'private' },
          ],
        },
      ]),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 3,
    name: en('server-network'),
  })
  const group = within(main).getByRole('group', { name: 'Bootstrap interface' })
  const radio = await within(group).findByRole('radio', { name: 'eno1' })
  const id = radio.getAttribute('aria-describedby')!.split(/\s+/)[0]!
  const line = document.getElementById(id)!
  expect(line.textContent).toBe(text)
  expect(line.tagName).toBe('P')
  // 3 dots in the IPv4, 5 colons in the IPv6.
  expect(line.querySelectorAll('wbr')).toHaveLength(8)
  // Each separator is immediately followed by a wbr.
  for (const w of line.querySelectorAll('wbr')) {
    expect(w.previousSibling?.textContent).toMatch(/[.:\]]$/)
  }
})

test('76 UB.3: the Value list control row aligns to the top, and the mono value and the Copy row label take the button’s own half-difference (2.5rem), not the fixed control token', () => {
  expect(
    declared(declsOf('.assets .field-control'), 'align-items', 'flex-start'),
  ).toBe(true)
  // The Copy button is an .ot-add of 2.5rem (80 px at 200 % text), so the
  // half-difference is taken from 2.5rem: var(--control-h) is a fixed 40 px
  // and leaves the value's first line 13.6 px above the button's centre at
  // 200 % text (fe/DESIGN.md 5.2 Value list, 76 UB.3 as corrected).
  const halfOfButton = String.raw`calc\(\s*\(\s*2\.5rem\s*-\s*1lh\s*\)\s*/\s*2\s*\)`
  expect(
    declared(
      declsOf('.assets .field-control > .mono'),
      'padding-top',
      halfOfButton,
    ),
  ).toBe(true)
  expect(
    declared(
      declsOf('.assets dt:has(+ dd .ot-add)'),
      'padding-top',
      halfOfButton,
    ),
  ).toBe(true)
})

test('76 UB.5: the Value list control row keeps nowrap, and the status line its margin rule', () => {
  expect(
    declared(declsOf('.assets .field-control'), 'flex-wrap', 'nowrap'),
  ).toBe(true)
  expect(declsOf(".assets dd p[role='status']")).not.toBe('')
})

// UB.6's filter: the decision is the pure function fe/ux/obscured.js and its
// behaviour is pinned in UxBugs76c.test.tsx (UB76c). The two grep tests that
// stood here (the source text of problems()) are gone: they stayed green
// through the defect, because a grep cannot see that axe's targets are
// arrays and `typeof target === 'string'` never matched.
