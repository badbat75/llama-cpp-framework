// Brief 138 (fe/briefs/138-speeds-placement.md), slice PL1: the link to the
// live traffic beside the node's name on the Overview. "138 SP138.n" is the
// brief's criterion n. The link is the only way to the window: the Gateway
// page has none (GatewayWindow134). The stale line's place is OverviewPoll131's;
// geometry and wrapping are the UX check's (states `overview`,
// `overview-no-gateway`).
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
  deferred,
  en,
  fakeBff,
  reply,
  SETTINGS,
  startAt,
  VERSION_HOST,
  type BffOptions,
} from './test/bff.ts'
import { declOf, parts, rulesOf } from './test/css.ts'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.restoreAllMocks()
  vi.unstubAllGlobals()
  startAt('')
})

const unit = (state: string, installed = true) => ({
  installed,
  enabled: state !== 'inactive',
  state,
})
const refused = () => reply(503, { key: 'client-unavailable', args: [] })

async function flush() {
  for (let i = 0; i < 10; i++)
    await act(async () => {
      await new Promise((r) => setTimeout(r, 0))
    })
}

async function open(over: BffOptions = {}) {
  const bff = fakeBff({ version: VERSION_HOST, ...over })
  render(<App />)
  await screen.findByRole('heading', { level: 2, name: VERSION_HOST.name })
  await flush()
  return bff
}

const main = () => screen.getByRole('main')
const h2 = () => within(main()).getByRole('heading', { level: 2 })
const links = () =>
  Array.from(main().querySelectorAll<HTMLAnchorElement>('a[href="#/traffic"]'))
const link = () => {
  expect(links(), 'one Show live traffic link').toHaveLength(1)
  return links()[0]!
}

test('138 SP138.1: the Instances section starts with div.instances-head, the h2 then the traffic link beside it, not in it', async () => {
  await open()
  const a = link()
  const row = main().querySelector('div.instances-head')!
  expect(row, 'the row').not.toBeNull()
  expect(Array.from(row.children)).toEqual([h2(), a])
  expect(h2().textContent).toBe(VERSION_HOST.name)
  expect(a.textContent).toContain(en('gateway-show-traffic'))
  expect(a.classList.contains('instance-show-log')).toBe(true)
  const icons = a.querySelectorAll('svg[aria-hidden="true"]')
  expect(icons).toHaveLength(2)
  const nav = document.querySelector('#nav a[href="#/settings/gateway"] svg')!
  expect(icons[0]!.innerHTML, 'the gateway menu’s icon').toBe(nav.innerHTML)
  expect(a.getAttribute('rel')).toBeNull()
})

test('138 SP138.1: it opens the one traffic window: target private-ai-traffic, 960 by 860', async () => {
  await open()
  const spy = vi
    .spyOn(window, 'open')
    .mockReturnValue({ focus: vi.fn() } as unknown as Window)
  const a = link()
  expect(a.getAttribute('target')).toBe('private-ai-traffic')
  fireEvent.click(a)
  expect(spy).toHaveBeenCalledOnce()
  expect(String(spy.mock.calls[0]![0])).toBe('#/traffic')
  expect(spy.mock.calls[0]!.slice(1)).toEqual([
    'private-ai-traffic',
    'popup,width=960,height=860',
  ])
})

test('138 SP138.2: while the gateway read is pending there is no link; installed, it comes', async () => {
  const read = deferred()
  await open({ navGateway: () => read.promise })
  expect(links()).toHaveLength(0)
  await act(async () => read.resolve(reply(200, unit('active'))))
  await flush()
  link()
})

test('138 SP138.2: with no gateway installed there is no link (guard)', async () => {
  const bff = await open({ navGateway: reply(200, unit('inactive', false)) })
  expect(bff.to('GET', '/api/gateway/enabled')).toHaveLength(1)
  expect(links()).toHaveLength(0)
})

test.each(['inactive', 'activating', 'failed'])(
  '138 SP138.2: installed with the unit %s the link is there',
  async (state) => {
    await open({ navGateway: reply(200, unit(state)) })
    link()
  },
)

test('138 SP138.2: with the gateway read failed the link is there, as the menu entry', async () => {
  await open({ navGateway: refused })
  link()
})

test('138 SP138.2: the Overview sends no gateway read of its own', async () => {
  vi.useFakeTimers({ toFake: ['setTimeout', 'clearTimeout', 'Date'] })
  const bff = fakeBff({ version: VERSION_HOST })
  render(<App />)
  const advance = async (ms: number) => {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(ms)
      for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(0)
    })
  }
  await advance(0)
  await advance(15_000)
  link()
  expect(bff.to('GET', '/api/gateway/enabled')).toHaveLength(1)
  expect(bff.to('GET', '/api/gateway/routes')).toHaveLength(0)
})

test.each<[string, BffOptions]>([
  ['loading', { instances: () => new Promise<Response>(() => {}) }],
  ['failed', { instances: refused }],
  ['empty', { instances: [] }],
])(
  '138 SP138.2: the link does not depend on the list of instances: %s',
  async (_, over) => {
    await open({ settings: SETTINGS, ...over })
    link()
  },
)

test('138 SP138.4: Tab reaches the link before the tiles', async () => {
  await open()
  const stops = Array.from(
    main().querySelectorAll<HTMLElement>(
      'a[href], button:not([disabled]), input:not([disabled])',
    ),
  )
  const tile = main().querySelector('ul.tiles a')!
  expect(tile, 'a tile').not.toBeNull()
  expect(stops.indexOf(link())).toBeGreaterThanOrEqual(0)
  expect(stops.indexOf(link())).toBeLessThan(stops.indexOf(tile as HTMLElement))
})

test('138 SP138.4: the row is a wrapping, centred flex row that holds the room of the h2, and a long name breaks anywhere', () => {
  const rules = rulesOf(
    readFileSync(join(process.cwd(), 'src/index.css'), 'utf8'),
  ).filter((r) => !r.inAt)
  const of = (selectors: string[], prop: string) =>
    rules
      .filter((r) => parts(r.selector).some((p) => selectors.includes(p)))
      .map((r) => declOf(r.body, prop))
      .filter((v) => v !== undefined)
      .at(-1)
  const row = (prop: string) => of(['.instances-head'], prop)
  const name = (prop: string) =>
    of(['.instances-head > h2', '.instances-head h2'], prop)
  expect(row('display')).toBe('flex')
  expect(row('flex-wrap')).toBe('wrap')
  expect(row('align-items')).toBe('center')
  expect(row('gap'), 'PL1 review: less under a wrapped name').toBe(
    'var(--space-1) var(--space-4)',
  )
  expect(row('justify-content'), 'right after the name').toBeUndefined()
  expect(row('margin'), "today's room of the h2").toBe(of(['h2'], 'margin'))
  expect(name('margin')).toBe('0')
  expect(row('overflow-wrap')).toBe('anywhere')
})
