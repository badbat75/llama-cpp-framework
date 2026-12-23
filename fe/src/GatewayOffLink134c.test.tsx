// fe/src/GatewayOffLink134c.test.tsx
// The live traffic window with the gateway off (brief 134, LT134.11) also
// offers the way to the gateway's settings, in a new tab (technique G201, as
// the window's other links, LT134.10).
import { act, cleanup } from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import { en, reply, startAt } from './test/bff.ts'
import { all, main, openTraffic, step, text } from './test/traffic.tsx'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

const open = (state: string, installed = true) =>
  openTraffic({
    gatewayRoutes: () => reply(503, { key: 'gateway-unreachable', args: [] }),
    gatewayEnabled: () =>
      reply(200, { installed, enabled: state !== 'inactive', state }),
  })

const settingsLinks = () => all('a[href="#/settings/gateway"]')

test.each(['inactive', 'failed'])(
  'off link: with the unit %s the Message is followed by "Open the gateway’s settings", which opens a new tab and says so',
  async (state) => {
    await open(state)
    await step(1000)
    const message = main().querySelector('#gateway-routes-message')!
    expect(settingsLinks()).toHaveLength(1)
    const a = settingsLinks()[0]!
    expect(a.parentElement).toBe(message)
    expect(a.getAttribute('target')).toBe('_blank')
    expect(a.getAttribute('rel')).toBe('noopener noreferrer')
    expect(a.lastElementChild?.matches('svg[aria-hidden="true"]')).toBe(true)
    expect(text(a)).toBe(
      `${en('gateway-traffic-open-settings')} ${en('gateway-traffic-opens-tab')}`,
    )
    expect(text(message)).toBe(`${en('gateway-routes-off')} ${text(a)}`)
  },
)

test.each<[string, string, boolean, string]>([
  ['starting', 'activating', true, 'gateway-routes-starting'],
  ['not answering', 'active', true, 'api-gateway-unreachable'],
  ['not installed', 'inactive', false, 'gateway-traffic-not-installed'],
])(
  'off link: not when the gateway is %s (the control: it is there when off)',
  async (_, state, installed, words) => {
    await open(state, installed)
    await step(1000)
    expect(text(main())).toContain(en(words))
    expect(settingsLinks()).toEqual([])
    cleanup()
    vi.useRealTimers()
    startAt('#/')
    await open('inactive')
    await step(1000)
    expect(settingsLinks()).toHaveLength(1)
  },
)

// The review's finding: the link holds the focus when a poll takes it away.
test.each<[string, string]>([
  ['starting', 'activating'],
  ['active but not answering', 'active'],
])(
  'off link: focused, and the next poll finds the gateway %s: the focus goes to the h1',
  async (_, next) => {
    let state = 'inactive'
    await openTraffic({
      gatewayRoutes: () => reply(503, { key: 'gateway-unreachable', args: [] }),
      gatewayEnabled: () =>
        reply(200, { installed: true, enabled: true, state }),
    })
    await step(1000)
    const a = settingsLinks()[0]!
    act(() => a.focus())
    expect(document.activeElement).toBe(a)
    state = next
    await step(5000)
    expect(a.isConnected, 'the link is gone').toBe(false)
    expect(document.activeElement).toBe(main().querySelector('h1'))
  },
)
