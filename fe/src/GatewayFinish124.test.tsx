// fe/src/GatewayFinish124.test.tsx
// Brief 124 (fe/briefs/124-gateway-synopsis-finish.md): the gateway page
// finished. "124 GS124.n" is the brief's criterion n. The rest of the brief is
// pinned by the tests it amends: GS124.1, .2 and .4 in
// GatewaySynopsis111.test.tsx, GS124.5 in the *Stale63 tests; GS124.8 is Rust.
// Geometry, contrast and the wrap (section 7) are the UX check's.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  held,
  navigate,
  quiet,
  reply,
  SETTINGS,
  startAt,
  type BffOptions,
  type SettingsBody,
} from './test/bff.ts'

const HASH = '#/settings/gateway'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Fixtures ────────────────────────────────────────────────────────────

const ROUTES_BODY = {
  paths: [
    {
      path: '/v1',
      endpoints: ['/v1/models'],
      models: [
        {
          name: 'Swift',
          available: true,
          instances: [
            {
              id: '0f902a3d',
              engine: 'strata',
              label: null,
              port: 23622,
              state: 'active',
              health: 'up',
              listed: true,
              routed: true,
            },
          ],
        },
      ],
    },
  ],
}

const ON: SettingsBody = {
  ...SETTINGS,
  gateway: { installed: true, enabled: true, state: 'active' },
}

/** The rows with no `gateway` row, and `gateway.listen` as given. */
function rowsWithout(listen: Record<string, unknown>) {
  const rows: Record<string, unknown> = {
    ...SETTINGS.settings,
    'gateway.listen': listen,
  }
  delete rows.gateway
  return rows as SettingsBody['settings']
}

/** The `gateway.listen` row as the manager writes it with no address to show. */
const listenRow = (reason: { key: string; args: string[] } | null) => ({
  value: null,
  effective: null,
  reason,
  bind: null,
  port: null,
  legacy: null,
  revision: null,
  urls: [],
})

const NOT_INSTALLED: SettingsBody = {
  ...SETTINGS,
  settings: rowsWithout(listenRow(null)),
  gateway: { installed: false, enabled: false, state: 'inactive' },
}

const UNREADABLE = {
  ...SETTINGS,
  settings: rowsWithout(
    listenRow({ key: 'node-file-unreadable', args: ['gateway.ini'] }),
  ),
  gateway: {
    installed: true,
    enabled: true,
    state: 'active',
    open: 'network',
  },
} as SettingsBody

async function arrive(options: BffOptions) {
  const bff = fakeBff(options)
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  return { bff, main: screen.getByRole('main') }
}

// ── GS124.7a: not installed ─────────────────────────────────────────────

test('124 GS124.7a: not installed, with no gateway row: the not-installed view, and no Read again', async () => {
  const { bff, main } = await arrive({ settings: NOT_INSTALLED })
  await within(main).findByText(en('settings-gateway-not-installed'))
  await quiet(bff)
  expect(within(main).getByText(en('settings-gateway-page-intro'))).toBeTruthy()
  expect(within(main).queryByText(en('settings-failed'))).toBeNull()
  expect(within(main).queryByRole('button')).toBeNull()
})

// ── GS124.7b: gateway.ini cannot be read ────────────────────────────────

async function unreadable() {
  const r = await arrive({
    settings: UNREADABLE,
    gatewayRoutes: () => reply(200, ROUTES_BODY),
  })
  await within(r.main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  await within(r.main).findByRole('heading', { level: 3 })
  await quiet(r.bff)
  return r
}

test('124 GS124.7b: an unreadable gateway.ini keeps the page: Switch, state, Models offered, API keys and the keyless warning, without the Client base URL', async () => {
  const { main } = await unreadable()
  const sw = within(main).getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement
  expect(sw.checked).toBe(true)
  expect(main.querySelector('#settings-gateway-state')).not.toBeNull()
  expect(main.querySelector('#gateway-routes ul.gateway-routes')).not.toBeNull()
  expect(
    within(main).getByRole('heading', {
      level: 2,
      name: en('gateway-keys-title'),
    }),
  ).toBeTruthy()
  expect(main.querySelector('#settings-gateway-open p.notice')).not.toBeNull()
  expect(main.querySelector('#settings-gateway-client-url')).toBeNull()
  expect(within(main).queryByText(en('settings-gateway-client-url'))).toBeNull()
  expect(within(main).queryByText(en('settings-failed'))).toBeNull()
})

test('124 GS124.7b: in the place of Address and limits: its h2, then one Notice naming the file, with no field, no Save, no live role', async () => {
  const { main } = await unreadable()
  const h2 = within(main).getByRole('heading', {
    level: 2,
    name: en('settings-gateway-settings-title'),
  })
  const notice = h2.nextElementSibling as HTMLElement
  expect(notice.tagName).toBe('P')
  expect(notice.id).toBe('settings-gateway-file-unreadable')
  expect(notice.classList.contains('notice')).toBe(true)
  expect(notice.querySelector('svg.icon'), 'the icon').not.toBeNull()
  expect(notice.textContent).toBe(
    en('settings-gateway-file-unreadable', 'gateway.ini'),
  )
  expect(
    notice.closest('[role="alert"], [role="status"], [aria-live]'),
  ).toBeNull()
  expect(
    Array.from(main.querySelectorAll('h2')).map((h) => h.textContent),
  ).toEqual([
    en('gateway-routes-title'),
    en('settings-gateway-settings-title'),
    en('gateway-keys-title'),
  ])
  for (const key of [
    'settings-gateway-settings-save',
    'settings-gateway-settings-save-restart',
  ])
    expect(
      within(main).queryByRole('button', { name: en(key) }),
      key,
    ).toBeNull()
  expect(main.querySelector('input[type="radio"]')).toBeNull()
  expect(main.querySelector('input[inputmode="numeric"]')).toBeNull()
})

test('124 GS124.7b: the section adds no Tab stop: after the last instance link comes the API keys card', async () => {
  const { main } = await unreadable()
  const stops = Array.from(
    main.querySelectorAll<HTMLElement>(
      'a[href], button, input, select, textarea, summary, [tabindex="0"]',
    ),
  )
  const link = main.querySelector<HTMLElement>(
    'a[href="#/instances/0f902a3d"]',
  )!
  const next = stops[stops.indexOf(link) + 1]!
  const keys = within(main).getByRole('heading', {
    level: 2,
    name: en('gateway-keys-title'),
  })
  expect(
    keys.compareDocumentPosition(next) & Node.DOCUMENT_POSITION_FOLLOWING,
    'the next stop is in the keys card',
  ).toBeTruthy()
})

// ── GS124.7c: anything else (guards, green before the slice) ────────────

test.each([
  [
    'a missing row with another reason',
    {
      ...ON,
      settings: rowsWithout(
        listenRow({ key: 'node-listen-invalid', args: ['x'] }),
      ),
    },
  ],
  [
    'a malformed row beside an unreadable reason',
    {
      ...UNREADABLE,
      settings: { ...UNREADABLE.settings, gateway: { inFlight: 5 } as never },
    },
  ],
])('124 GS124.7c: %s: settings-failed and Read again', async (_n, settings) => {
  const { main } = await arrive({ settings })
  await within(main).findByText(en('settings-failed'))
  expect(within(main).getByRole('button')).toBeTruthy()
  expect(main.querySelector('#settings-gateway-file-unreadable')).toBeNull()
})

// ── GS124.6: Live updates turned On ─────────────────────────────────────

function exactClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
      'requestAnimationFrame',
      'cancelAnimationFrame',
    ],
  })
}

async function settle() {
  await act(async () => {
    await new Promise((resolve) => setImmediate(resolve))
  })
}

async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    const d = Math.min(500, left)
    await act(async () => {
      await vi.advanceTimersByTimeAsync(d)
    })
    await settle()
  }
}

const staleOf = () =>
  document.querySelector<HTMLElement>('#gateway-routes div.stale-state')!

/**
 * Good at 0 s, failed reads until the line shows, Live updates Off, then On
 * with that read held. `answered` is the moment of the good answer.
 */
async function offThenOn() {
  const h = held()
  let i = 0
  const bff = fakeBff({
    settings: ON,
    gatewayRoutes: (init?: RequestInit) => {
      i += 1
      if (i === 1) return reply(200, ROUTES_BODY)
      if (i <= 4) return reply(503, { key: 'gateway-unreachable', args: [] })
      return h.answer(init)
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate(HASH)
  for (let k = 0; k < 10; k++) await settle()
  const answered = new Date().toISOString()
  await step(15_000)
  expect(staleOf().querySelector('p.notice'), 'the line shows').not.toBeNull()
  const sw = document.querySelector<HTMLInputElement>('#gateway-routes-live')!
  fireEvent.click(sw)
  await settle()
  expect(staleOf().textContent, 'hidden while Off').toBe('')
  fireEvent.click(sw)
  await settle()
  expect(i, 'one read at once, still open').toBe(5)
  return { h, answered }
}

test('124 GS124.6: On again shows no old stale line while the read is open, nor after it succeeds', async () => {
  const { h } = await offThenOn()
  expect(staleOf().textContent, 'while the read is open').toBe('')
  h.resolve(reply(200, ROUTES_BODY))
  await settle()
  expect(staleOf().textContent, 'after the good read').toBe('')
})

test('124 GS124.6: On again and the read fails: the line comes then, with the moment of the last good answer', async () => {
  const { h, answered } = await offThenOn()
  expect(staleOf().textContent, 'not before the read ends').toBe('')
  h.resolve(reply(500, { key: 'client-failed', args: [] }))
  await settle()
  expect(staleOf().querySelector('time')?.getAttribute('datetime')).toBe(
    answered,
  )
})

// ── GS124.1 to GS124.3: the sheet, as text ──────────────────────────────

/** The declarations of every rule whose selector list holds `selector`. */
function declarations(selector: string): string {
  const css = readFileSync(
    join(import.meta.dirname, 'index.css'),
    'utf8',
  ).replace(/\/\*[\s\S]*?\*\//g, '')
  return Array.from(css.matchAll(/([^{}]+)\{([^{}]*)\}/g))
    .filter((m) =>
      m[1]!
        .split(',')
        .map((s) => s.trim())
        .includes(selector),
    )
    .map((m) => m[2]!)
    .join('\n')
}

test('124 GS124.1: the endpoints paragraph is small and muted, its code too', () => {
  const p = declarations('.gateway-routes-endpoints')
  expect(p).toMatch(/font-size:\s*var\(--fs-sm\)/)
  expect(p).toMatch(/(^|[\s;])color:\s*var\(--muted\)/)
  const code = declarations('.gateway-routes-endpoints code')
  expect(code).not.toMatch(/font-size:(?!\s*(inherit|var\(--fs-sm\)))/)
  expect(code).not.toMatch(/(^|[\s;])color:(?!\s*(inherit|var\(--muted\)))/)
})

test('124 GS124.2: the instances list has the class rules: space above, no markers, its lines as before', () => {
  const list = '.gateway-routes-instances'
  const ul = declarations(list) + declarations(`ul${list}`)
  expect(ul).toMatch(
    /margin-top:\s*var\(--space-1\)|margin:\s*var\(--space-1\) 0 0/,
  )
  expect(ul).toMatch(/list-style:\s*none/)
  expect(ul).toMatch(/padding:\s*0/)
  expect(declarations(`${list} > li`)).toMatch(/display:\s*flex/)
  expect(declarations(`${list} > li + li`)).toMatch(
    /margin-top:\s*var\(--space-1\)/,
  )
  expect(declarations(`${list} a`)).toMatch(/min-height:\s*24px/)
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  expect(css).not.toContain('.gateway-routes-by')
})

test('124 GS124.3: 24 px above each path heading, by the class its h3 carries', async () => {
  const { main } = await arrive({
    settings: ON,
    gatewayRoutes: () => reply(200, ROUTES_BODY),
  })
  const h3 = await within(main).findByRole('heading', { level: 3 })
  expect(h3.classList.contains('gateway-routes-path')).toBe(true)
  expect(declarations('.gateway-routes-path')).toMatch(
    /margin-top:\s*var\(--space-5\)|margin:\s*var\(--space-5\) /,
  )
})
