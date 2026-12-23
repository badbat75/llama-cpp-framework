// fe/src/LogReview71.test.tsx
// Brief 71 (fe/briefs/71-log-screen.md), the design review of 2026-12-12
// (build/ux-review/r717074/): the sheet is read as text (jsdom applies none),
// the markup is rendered. Geometry belongs to the UX check.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { EN, fakeBff, reply, startAt } from './test/bff.ts'

const SHEET = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')
const STRINGS = readFileSync(
  join(import.meta.dirname, 'strings', 'en_US.json'),
  'utf8',
)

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

test('71 LG.35 (review): the time column stacks under 16rem of the box (rem, not ch)', () => {
  expect(SHEET).toMatch(/@container\s*\(\s*width\s*<\s*16rem\s*\)\s*\{/)
  expect(SHEET).not.toMatch(/@container\s*\(\s*width\s*<\s*28ch\s*\)/)
})

test('71 LG.7 (review): the box and the skeleton are max(16rem, 100dvh - 25rem) high', () => {
  const h = /(^|[;\s])height\s*:\s*max\(16rem,\s*100dvh\s*-\s*25rem\)\s*;/
  expect(declsOf('.logs-box')).toMatch(h)
  expect(declsOf('.logs-skeleton')).toMatch(h)
})

test('71 LG.13 (review): the filter row wraps and its field is flex: 1 1 10rem', () => {
  expect(declared(declsOf('.logs-filter-row'), 'flex-wrap', 'wrap')).toBe(true)
  expect(declared(declsOf('.logs-filter-row input'), 'flex', '1 1 10rem')).toBe(
    true,
  )
})

test('71 LG.17 (review), section 2: the strings: logs-empty points to Follow, the 10 000 holds a no-break space (JSON and mirror)', () => {
  const empty =
    'This log has no lines yet. Turn Follow on to see new ones as they are written.'
  expect(EN['logs-empty']).toBe(empty)
  expect(JSON.parse(STRINGS)['logs-empty']).toBe(empty)
  for (const s of [
    EN['logs-download-filter-note'],
    JSON.parse(STRINGS)['logs-download-filter-note'],
  ]) {
    expect(s).toMatch(/10[\u00A0\u202F]000/)
    expect(s).not.toMatch(/10 000/)
  }
})

test("71 LG.13b (review): the search icon sits on the field's line: a top that is not auto, align-self flex-start", () => {
  const body = declsOf('.logs-filter-row > .icon')
  expect(body, 'the icon rule exists').not.toBe('')
  expect(body, 'a top that is not auto').toMatch(
    /(^|[;\s])top\s*:\s*(?!auto\b)[^;]+(;|$)/,
  )
  expect(declared(body, 'align-self', 'flex-start')).toBe(true)
})

// ── Rendering ────────────────────────────────────────────────────────────

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

async function openManagerLog(download: () => Response) {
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
      if (path.includes('/download')) return Promise.resolve(download())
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
  return within(screen.getByRole('main'))
}

test("71 LG.5 (review, amended by LG71c): the hint is the filter wrapper's last child, after its field row", async () => {
  const m = await openManagerLog(() => reply(200, ''))
  await m.findByRole('button', { name: EN['logs-download'] })
  // The Download button stands while the tail is still pending, but the
  // wrapper mounts behind the `filterable` gate (LogScreen.tsx), a commit
  // after it: wait for the wrapper itself, never query once.
  const filter = await waitFor(() => {
    const wrapper = document.querySelector('.logs-filter')
    expect(wrapper, 'the filter wrapper is there').not.toBeNull()
    return wrapper
  })
  const hints = filter!.querySelectorAll('.logs-filter-hint')
  expect(hints.length, 'the hint is on the page once, inside the filter').toBe(
    1,
  )
  expect(
    filter!.lastElementChild?.classList.contains('logs-filter-hint'),
    'the hint is the last child of .logs-filter, after the field row',
  ).toBe(true)
})

test('71 LG.19 (review): the download refusal carries the circle-alert icon before its text', async () => {
  const m = await openManagerLog(() =>
    reply(503, { key: 'log-unavailable', args: [] }),
  )
  await m.findByText('a line')
  fireEvent.click(await m.findByRole('button', { name: EN['logs-download'] }))
  await waitFor(() =>
    expect(document.querySelector('p.logs-alert')!.textContent).not.toBe(''),
  )
  const alert = document.querySelector('p.logs-alert')!
  const icon = alert.children[0]
  expect(icon?.tagName.toLowerCase(), 'an svg first').toBe('svg')
  expect(icon!.getAttribute('class')).toBe('icon')
  expect(
    icon!.querySelector('circle[r="10"]'),
    'the circle-alert shape',
  ).not.toBeNull()
  expect(alert.textContent).toContain(EN['api-log-unavailable'])
})
