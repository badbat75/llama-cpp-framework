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
import { fakeStream } from './test/stream.ts'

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

test('71 LG.17 (review), section 2: the strings: logs-empty points to Follow, the 10 000 holds a no-break space (JSON and mirror)', () => {
  const empty =
    'This log has no lines yet. With Follow on, new ones appear here as they are written.'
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
      if (path.endsWith('/stream'))
        return Promise.resolve(fakeStream().respond(init))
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
  await waitFor(() => expect(document.querySelector('main h1')).not.toBeNull())
  return within(screen.getByRole('main'))
}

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
