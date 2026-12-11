// fe/src/PageIsLoop.test.tsx
// LO4: the page's own host counts as loopback when it is `*.localhost` or an
// IPv4-mapped loopback address, so a loopback target saved from such a page
// shows no "not on the server machine" warning (SaveSection.tsx `pageIsLoop`).
// The seam is the Web UI group of the Network page, as SettingsWebMove57 pins
// it: the question's local Notice (`settings-web-confirm-local`).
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
import { en, fakeBff, navigate, SETTINGS, startAt } from './test/bff.ts'

const HASH = '#/settings/network'

/** The page's host as the browser shows it (`location.hostname`), as
 * SettingsWebMove57 stands it in: jsdom fixes its own host at `localhost`. */
function fromHost(hostname: string) {
  const real = window.location
  vi.stubGlobal(
    'location',
    new Proxy(real, {
      get(target, key) {
        if (key === 'hostname') return hostname
        const value = Reflect.get(target, key) as unknown
        return typeof value === 'function' ? value.bind(target) : value
      },
      set(target, key, value) {
        Reflect.set(target, key, value)
        return true
      },
    }),
  )
}

/** The Web UI row unticked at 0.0.0.0:23601, so a loopback target is a move
 * from a network address and the network Notice stays out of the way. */
function webSettings() {
  const settings: Record<string, Record<string, unknown>> = {}
  for (const [id, row] of Object.entries(SETTINGS.settings))
    settings[id] = { ...row }
  settings['web.listen'] = {
    ...settings['web.listen'],
    value: '0.0.0.0:23601',
    effective: '0.0.0.0:23601',
  }
  return { ...SETTINGS, settings }
}

beforeEach(() => {
  fromHost('aorus.lan')
  startAt('#/')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The app signed in, the Network page read, and the Web UI address typed
 * and its question opened for `target`. Returns the local Notice element. */
async function askLocal(target: string) {
  fakeBff({ settings: webSettings() })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', {
    level: 2,
    name: en('settings-web-title'),
  })
  const input = document.getElementById(
    'settings-web-control',
  ) as HTMLInputElement
  fireEvent.change(input, { target: { value: target } })
  const save = document.getElementById('settings-web-save') as HTMLButtonElement
  save.focus()
  fireEvent.click(save)
  await waitFor(() =>
    expect(
      document.getElementById('settings-web-confirm'),
      'the question opens',
    ).not.toBeNull(),
  )
  return document.getElementById('settings-web-confirm-local')
}

// ── LO4: a loopback page does not get the warning ──────────────────────

test('LO4: a page on app.localhost is loopback, so a loopback target shows no local warning', async () => {
  fromHost('app.localhost')
  const local = await askLocal('127.0.0.1:23611')
  expect(local, 'no local Notice on a *.localhost page').toBeNull()
})

test.each([
  ['[::ffff:127.0.0.1]', 'the dotted IPv4-mapped form'],
  ['[::ffff:7f00:1]', 'the hex IPv4-mapped form, as the URL parser writes it'],
])(
  'LO4: a page on %s (%s) is loopback, so a loopback target shows no local warning',
  async (host) => {
    fromHost(host)
    const local = await askLocal('127.0.0.1:23611')
    expect(local, 'no local Notice on an IPv4-mapped loopback page').toBeNull()
  },
)

// ── LO4 guards: the warning still shows where the page is elsewhere ────

test('LO4 guard: a LAN page (192.168.50.210) still gets the local warning for a loopback target', async () => {
  fromHost('192.168.50.210')
  const local = await askLocal('127.0.0.1:23611')
  expect(local?.textContent?.trim(), 'the local Notice shows').toContain(
    en('settings-web-move-local', '127.0.0.1:23611'),
  )
})

test('LO4 guard: a host named notlocalhost.example is not loopback, so it still gets the local warning', async () => {
  fromHost('notlocalhost.example')
  const local = await askLocal('127.0.0.1:23611')
  expect(local, 'the local Notice shows').not.toBeNull()
})

test.each([
  ['[::ffff:7f00:1:2:3]', 'five groups after the IPv4-mapped prefix'],
  ['[::ffff:7f00:1:2]', 'two groups after the IPv4-mapped prefix'],
  ['[::ffff:7f00]', 'no group after the prefix: 0.0.127.0, not loopback'],
])(
  'LO4: a page on %s (%s) is not loopback, so a loopback target still gets the local warning',
  async (host) => {
    fromHost(host)
    const local = await askLocal('127.0.0.1:23611')
    expect(local, 'the local Notice shows').not.toBeNull()
    expect(local?.textContent?.trim()).toContain(
      en('settings-web-move-local', '127.0.0.1:23611'),
    )
  },
)

test.each([
  ['localhost.evil.com', 'a name that starts with localhost'],
  ['127.0.0.1.evil', 'a name that starts with an IPv4 loopback address'],
])(
  'LO4 guard: a page on %s (%s) is not loopback, so it still gets the local warning',
  async (host) => {
    fromHost(host)
    const local = await askLocal('127.0.0.1:23611')
    expect(local?.textContent?.trim(), 'the local Notice shows').toContain(
      en('settings-web-move-local', '127.0.0.1:23611'),
    )
  },
)
