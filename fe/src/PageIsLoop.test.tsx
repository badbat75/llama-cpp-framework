// fe/src/PageIsLoop.test.tsx
// LO4: the page's own host counts as loopback when it is `*.localhost` or an
// IPv4-mapped loopback address, so a loopback target saved from such a page
// shows no "not on the server machine" warning (SaveSection.tsx `pageIsLoop`).
// The seam is the Web UI group of the Network page, as SettingsWebMove57 pins
// it: the question's local Notice (its sentence, 66b: the Bind choice's localhost alone).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import { en, fakeBff, navigate, settingsWith, startAt } from './test/bff.ts'
import { section } from './test/bindSection.ts'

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

/** The Web UI row saved as localhost and eno1 (66b): choosing localhost alone
 * from a remote page is the move the local warning is for. */
function webSettings() {
  return settingsWith({
    'web.listen': {
      value: null,
      effective: '0.0.0.0:23601',
      bind: 'localhost, eno1',
      port: 23601,
      legacy: null,
      revision: 'w1',
      urls: [],
    },
  })
}

const LOCAL_SENTENCE =
  'This browser is not on the server machine, and on localhost the web UI answers only there. Only a shell on the server can move it back:'

beforeEach(() => {
  fromHost('aorus.lan')
  startAt('#/')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The app signed in, the Network page read, eno1 unticked (localhost alone)
 * and the question opened. Returns the local Notice (the deepest element of
 * the question holding its sentence and a code element), or null. */
async function askLocal() {
  fakeBff({ settings: webSettings() })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const web = section(en('settings-web-title'))
  await web.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(web.getByRole('checkbox', { name: 'eno1' }))
  const save = web.getByRole('button', { name: en('settings-web-save') })
  save.focus()
  fireEvent.click(save)
  await waitFor(() =>
    expect(
      web.queryByRole('group', { name: /^Move the web UI to port/ }),
      'the question opens',
    ).not.toBeNull(),
  )
  const group = web.getByRole('group', { name: /^Move the web UI to port/ })
  const hit = Array.from(group.querySelectorAll<HTMLElement>('*')).filter(
    (el) =>
      el.textContent?.includes(LOCAL_SENTENCE) === true &&
      el.querySelector('code') !== null,
  )
  return hit.length === 0 ? null : hit[hit.length - 1]!
}

// ── LO4: a loopback page does not get the warning ──────────────────────

test('LO4: a page on app.localhost is loopback, so a loopback target shows no local warning', async () => {
  fromHost('app.localhost')
  const local = await askLocal()
  expect(local, 'no local Notice on a *.localhost page').toBeNull()
})

test.each([
  ['[::ffff:127.0.0.1]', 'the dotted IPv4-mapped form'],
  ['[::ffff:7f00:1]', 'the hex IPv4-mapped form, as the URL parser writes it'],
])(
  'LO4: a page on %s (%s) is loopback, so a loopback target shows no local warning',
  async (host) => {
    fromHost(host)
    const local = await askLocal()
    expect(local, 'no local Notice on an IPv4-mapped loopback page').toBeNull()
  },
)

// ── LO4 guards: the warning still shows where the page is elsewhere ────

test('LO4 guard: a LAN page (192.168.50.210) still gets the local warning for a loopback target', async () => {
  fromHost('192.168.50.210')
  const local = await askLocal()
  expect(local?.textContent?.trim(), 'the local Notice shows').toContain(
    LOCAL_SENTENCE,
  )
})

test('LO4 guard: a host named notlocalhost.example is not loopback, so it still gets the local warning', async () => {
  fromHost('notlocalhost.example')
  const local = await askLocal()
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
    const local = await askLocal()
    expect(local, 'the local Notice shows').not.toBeNull()
    expect(local?.textContent?.trim()).toContain(LOCAL_SENTENCE)
  },
)

test.each([
  ['localhost.evil.com', 'a name that starts with localhost'],
  ['127.0.0.1.evil', 'a name that starts with an IPv4 loopback address'],
])(
  'LO4 guard: a page on %s (%s) is not loopback, so it still gets the local warning',
  async (host) => {
    fromHost(host)
    const local = await askLocal()
    expect(local?.textContent?.trim(), 'the local Notice shows').toContain(
      LOCAL_SENTENCE,
    )
  },
)
