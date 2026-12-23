// Brief 131 (fe/briefs/131-web-ui-leftovers.md), parts 3 and 2 (UL131.7 on the
// Gateway page): the Overview reads its list every 5 s. Names `131 UL131.n:`.
// The page runs on a fake clock; every advance is exact.
import {
  act,
  cleanup,
  fireEvent,
  render,
  screen,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  navigate,
  reply,
  SETTINGS,
  startAt,
  type Instance,
} from './test/bff.ts'

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(document, 'visibilityState')
  startAt('')
})

const NOW = new Date(2026, 11, 11, 12, 0, 0).getTime()

function row(id: string, state = 'inactive'): Instance {
  return {
    id,
    label: id === 'a1' ? 'Alpha' : 'Bravo',
    engine: 'llama.cpp',
    state,
    bind: 'all',
    dynamicPort: false,
    urls: [],
    group: null,
    startOnRequest: false,
    switching: null,
  }
}
const ROWS = [row('a1'), row('b2')]

async function advance(ms: number) {
  await act(async () => {
    await vi.advanceTimersByTimeAsync(ms)
    for (let i = 0; i < 20; i++) await vi.advanceTimersByTimeAsync(0)
  })
}

async function open(instances: Parameters<typeof fakeBff>[0] = {}) {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
  vi.setSystemTime(NOW)
  startAt('#/')
  const bff = fakeBff({ instances: ROWS, ...instances })
  render(<App />)
  await advance(0)
  return { bff, reads: () => bff.to('GET', '/api/instances').length }
}

const main = () => screen.getByRole('main')
const link = (id: string) =>
  main().querySelector<HTMLAnchorElement>(
    `a.tile-id[href="#/instances/${id}"]`,
  )!
const tile = (id: string) => link(id).closest('li')!
const badge = (id: string) => tile(id).querySelector('.badge')!.textContent

function show(state: 'visible' | 'hidden') {
  Object.defineProperty(document, 'visibilityState', {
    configurable: true,
    get: () => state,
  })
  act(() => {
    document.dispatchEvent(new Event('visibilitychange'))
  })
}

const failing = () => reply(503, { key: 'client-unavailable', args: [] })
const ended = () => reply(401, { key: 'session-required', args: [] })

test('131 UL131.8: the list is read again 5 s after each answer', async () => {
  const { reads } = await open()
  expect(reads()).toBe(1)
  await advance(4999)
  expect(reads()).toBe(1)
  await advance(1)
  expect(reads()).toBe(2)
  await advance(5000)
  expect(reads()).toBe(3)
})

test("131 UL131.8: a tile's own read holds the poll off: 5 s from its answer", async () => {
  const { bff, reads } = await open()
  await advance(3000)
  bff.setInstances([row('a1', 'active'), row('b2')])
  fireEvent.click(
    within(tile('a1')).getByRole('button', {
      name: `${en('run-start')} Alpha`,
    }),
  )
  await advance(0)
  expect(reads(), "the write's read").toBe(2)
  await advance(4999)
  expect(reads()).toBe(2)
  await advance(1)
  expect(reads()).toBe(3)
})

test('131 UL131.9: no read while hidden, one at once on the return, then every 5 s', async () => {
  const { reads } = await open()
  await advance(5000)
  expect(reads(), 'the poll is on').toBe(2)
  show('hidden')
  await advance(60_000)
  expect(reads()).toBe(2)
  show('visible')
  await advance(0)
  expect(reads()).toBe(3)
  await advance(5000)
  expect(reads()).toBe(4)
})

test('131 UL131.9: no read after the Overview is left', async () => {
  const { reads } = await open()
  await advance(5000)
  expect(reads(), 'the poll is on').toBe(2)
  navigate('#/about')
  await advance(0)
  const left = reads()
  await advance(20_000)
  expect(reads()).toBe(left)
})

test('131 UL131.9: a failed first read starts no poll (guard)', async () => {
  const { reads } = await open({ instances: failing })
  await advance(20_000)
  expect(reads()).toBe(1)
  expect(
    within(main()).getByRole('button', { name: en('read-again') }),
  ).toBeDefined()
})

test('131 UL131.10: an answer redraws the tiles in place: same nodes, focus and line unmoved, no skeleton', async () => {
  const { bff } = await open()
  const node = tile('a1')
  const said = [...main().querySelectorAll('[role="status"]')].map(
    (el) => el.textContent,
  )
  link('a1').focus()
  bff.setInstances([row('a1', 'active'), row('b2')])
  await advance(5000)
  expect(badge('a1')).toContain(en('instance-state-active'))
  expect(tile('a1')).toBe(node)
  expect(document.activeElement).toBe(link('a1'))
  expect(main().textContent).not.toContain(en('instances-loading'))
  expect(
    [...main().querySelectorAll('[role="status"]')].map((el) => el.textContent),
  ).toEqual(said)
})

test('131 UL131.11: failed reads keep the tiles and after 15 s say the state is stale, until the next good one', async () => {
  const { bff } = await open()
  const region = () => main().querySelector('.stale-state')!
  const h2 = within(main()).getByRole('heading', { level: 2 })
  expect(region(), 'the region is there with the list').not.toBeNull()
  expect(region().getAttribute('role')).toBe('status')
  // 138 SP138.1, SP138.3: the h2 stands in the head row, the line stays next.
  const head = h2.closest('div.instances-head')!
  expect(head.nextElementSibling).toBe(region())
  expect(region().nextElementSibling).toBe(main().querySelector('ul.tiles'))
  expect(region().textContent).toBe('')
  bff.setInstances(failing)
  await advance(5000)
  // A 200 that is not a list is a failed read too.
  bff.setInstances(() => reply(200, {}))
  await advance(5000)
  expect(region().textContent).toBe('')
  await advance(5000)
  const since = new Date(NOW).toLocaleTimeString(undefined, {
    timeStyle: 'medium',
  })
  expect(region().textContent).toBe(en('stale-state', since))
  expect(tile('a1')).toBeDefined()
  bff.setInstances(ROWS)
  await advance(5000)
  expect(region().textContent).toBe('')
})

test('131 UL131.12: a 401 of the poll with the New instance form closed signs out', async () => {
  const { bff } = await open()
  bff.setInstances(ended)
  await advance(5000)
  expect(screen.getByText(en('signin-session-ended'))).toBeDefined()
})

test('131 UL131.12: with the form open a 401 is a failed read: the poll goes on and the typed name stays; closed, the next one signs out', async () => {
  const { bff, reads } = await open()
  const plus = () =>
    within(main()).getByRole('button', { name: en('instances-new') })
  fireEvent.click(plus())
  await advance(0)
  const name = () =>
    within(main()).getByRole('textbox', {
      name: en('profile-name-label'),
    }) as HTMLInputElement
  fireEvent.change(name(), { target: { value: 'typed' } })
  bff.setInstances(ended)
  const before = reads()
  await advance(5000)
  await advance(5000)
  await advance(5000)
  expect(reads(), 'the poll goes on').toBe(before + 3)
  expect(screen.queryByText(en('signin-session-ended'))).toBeNull()
  expect(name().value).toBe('typed')
  expect(main().querySelector('.stale-state p')).not.toBeNull()
  fireEvent.click(plus())
  await advance(5000)
  expect(screen.getByText(en('signin-session-ended'))).toBeDefined()
})

test('131 UL131.7 (as 134 moves it): the traffic window has its Live updates Switch as label, Switch, word', async () => {
  startAt('#/traffic')
  fakeBff({
    settings: {
      ...SETTINGS,
      gateway: { installed: true, enabled: true, state: 'active' },
    },
  })
  render(<App />)
  const sw = await screen.findByRole('switch', { name: en('node-usage-live') })
  expect(sw.id).toBe('gateway-routes-live')
  expect(sw.previousSibling?.textContent).toBe(en('node-usage-live'))
  expect(sw.nextElementSibling?.textContent).toBe(en('node-usage-live-on'))
})
