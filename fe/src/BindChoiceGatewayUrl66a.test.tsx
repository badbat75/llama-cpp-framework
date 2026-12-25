// fe/src/BindChoiceGatewayUrl66a.test.tsx
// Brief 66 (fe/briefs/66-bind-choice.md), slice 66a, criterion BC.12: Settings >
// Gateway's Client base URL follows the gateway row's `urls`, except for
// `bind: "all"`, which keeps the page-host rule. "66a BC.12" is the brief's
// criterion (section 3).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  gatewayRow,
  navigate,
  reply,
  settingsWith,
  startAt,
  type BffOptions,
  type SettingRow,
} from './test/bff.ts'

const HASH = '#/settings/gateway'
const URL_ID = 'settings-gateway-client-url'
const COPY = 'Copy client base URL'

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  Reflect.deleteProperty(navigator, 'clipboard')
  startAt('')
})

/** The clipboard a secure page sees, with its writes recorded. */
function stubClipboard() {
  const writeText = vi.fn(async () => {})
  Object.defineProperty(navigator, 'clipboard', {
    value: { writeText },
    configurable: true,
  })
  return writeText
}

/** The gateway row with `over`, the fixture's effective address kept. */
function row(over: Partial<SettingRow>): BffOptions['settings'] {
  return settingsWith({ 'gateway.listen': { revision: 'r1', ...over } })
}

/** The app signed in, then the Gateway page, read at arrival. */
async function open(settings: BffOptions['settings']) {
  fakeBff({ settings })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  await screen.findByRole('heading', { name: en('settings-gateway-title') })
}

// The bff answers `urls` as `http://<addr>:<port>/` (crates/core/src/bind.rs
// `urls`): a trailing slash, no `/v1`. The page appends `v1` to it.

test('66a BC.12: the Client base URL shows urls[0] of the gateway row with v1 appended', async () => {
  await open(
    row({
      bind: 'localhost, eno1',
      port: 23600,
      urls: ['http://192.168.50.210:23600/', 'http://[2001:db8::7]:23600/'],
    }),
  )
  await waitFor(() =>
    expect(document.getElementById(URL_ID)?.textContent).toBe(
      'http://192.168.50.210:23600/v1',
    ),
  )
})

test('66a BC.12: Copy copies the Client base URL the page shows', async () => {
  const writeText = stubClipboard()
  await open(
    row({
      bind: 'localhost, eno1',
      port: 23600,
      urls: ['http://192.168.50.210:23600/'],
    }),
  )
  await waitFor(() =>
    expect(document.getElementById(URL_ID)?.textContent).toBe(
      'http://192.168.50.210:23600/v1',
    ),
  )
  fireEvent.click(screen.getByRole('button', { name: COPY }))
  await waitFor(() =>
    expect(writeText).toHaveBeenCalledWith('http://192.168.50.210:23600/v1'),
  )
})

test('66a BC.12: a url without its trailing slash still gives exactly one slash before v1', async () => {
  await open(
    row({
      bind: 'localhost, eno1',
      port: 23600,
      urls: ['http://192.168.50.210:23600'],
    }),
  )
  await waitFor(() =>
    expect(document.getElementById(URL_ID)?.textContent).toBe(
      'http://192.168.50.210:23600/v1',
    ),
  )
})

test('66a BC.12: a bind of all keeps the page-host rule from the effective address, not urls', async () => {
  await open(
    row({
      bind: 'all',
      port: 23600,
      urls: ['http://192.168.50.210:23600/'],
    }),
  )
  await waitFor(() =>
    expect(document.getElementById(URL_ID)?.textContent).toBe(
      'http://10.1.2.3:23600/v1',
    ),
  )
})

test('66a BC.12: an empty urls shows no Client base URL and no Copy button', async () => {
  await open(row({ bind: 'localhost', port: 23600, urls: [] }))
  expect(document.getElementById(URL_ID), 'no URL').toBeNull()
  expect(screen.queryByRole('button', { name: COPY }), 'no Copy').toBeNull()
})

test('66a BC.12: a saved change to All interfaces moves the Client base URL with no reload (user, 2026-12-25)', async () => {
  const row = (over: Partial<SettingRow>, revision: string) =>
    settingsWith({
      'gateway.listen': { port: 23600, revision, ...over },
      gateway: gatewayRow({ revision }) as Partial<SettingRow>,
    })
  let reads = 0
  fakeBff({
    interfaces: () =>
      reply(200, [
        {
          name: 'eno1',
          up: true,
          loopback: false,
          addresses: [{ ip: '192.168.50.210', scope: 'private' }],
        },
      ]),
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? row(
              {
                bind: 'localhost',
                effective: '127.0.0.1:23600',
                urls: ['http://127.0.0.1:23600/'],
              },
              'r1',
            )
          : row(
              {
                bind: 'all',
                effective: '0.0.0.0:23600',
                urls: ['http://192.168.50.210:23600/'],
              },
              'r2',
            ),
      )
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const shown = () => document.getElementById(URL_ID)?.textContent
  await waitFor(() => expect(shown()).toBe('http://127.0.0.1:23600/v1'))
  await screen.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(screen.getByRole('radio', { name: en('bind-all') }))
  fireEvent.click(
    screen.getByRole('button', {
      name: new RegExp(
        `^(${en('settings-gateway-settings-save')}|${en('settings-gateway-settings-save-restart')})$`,
      ),
    }),
  )
  await waitFor(() =>
    expect(shown()).toBe(`http://${window.location.hostname}:23600/v1`),
  )
})

/** The Settings > Gateway page as a browser on the IPv6 host `[::1]` loads it:
 * `location.hostname` keeps the brackets. */
test('66a BC.12: a page opened at [::1] counts as loopback, so the Client base URL keeps urls[0] (66a review D2)', async () => {
  startAt(HASH)
  const real = window.location
  vi.stubGlobal(
    'location',
    new Proxy(real, {
      get(target, key) {
        if (key === 'hostname') return '[::1]'
        const value = Reflect.get(target, key) as unknown
        return typeof value === 'function' ? value.bind(target) : value
      },
    }),
  )
  fakeBff({
    settings: row({
      bind: 'localhost, eno1',
      port: 23600,
      urls: ['http://127.0.0.1:23600/', 'http://192.168.50.210:23600/'],
    }),
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await waitFor(() =>
    expect(document.getElementById(URL_ID)?.textContent).toBe(
      'http://127.0.0.1:23600/v1',
    ),
  )
})
