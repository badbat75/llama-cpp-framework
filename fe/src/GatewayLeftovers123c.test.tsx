// Brief 123 (fe/briefs/123-small-leftovers.md), slice 123c: the Gateway page's
// leftovers. "SL123.n" is the brief's criterion n. SL123.11 pins the structure
// (one wrapper around the section's end) and SL123.13 the URL's break points;
// the placement, the lines' right edge (SL123.12), the port on one line and the
// table heads are geometry, which jsdom does not draw: the UX check's.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, expect, test } from 'vitest'
import App from './App.tsx'
import {
  en,
  fakeBff,
  gatewayRow,
  held,
  navigate,
  reply,
  settingsWith,
  startAt,
  stubDialog,
  type BffOptions,
  type SettingRow,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const gw = section(en('settings-gateway-settings-title'))

beforeEach(() => startAt('#/'))
afterEach(() => {
  cleanup()
  startAt('')
})

function body(listen: Partial<SettingRow> = {}) {
  return settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'l1',
        ...listen,
      },
      gateway: gatewayRow({ revision: 'g1' }) as Partial<SettingRow>,
    },
    { gateway: { installed: true, enabled: true, state: 'active' } },
  )
}

async function loaded(options: BffOptions = {}) {
  fakeBff({ settings: body(), ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate('#/settings/gateway')
  await gw.findByRole('group', { name: en('bind-legend') })
  return screen.getByRole('main')
}

const byId = (id: string) => document.getElementById(id)!
const save = () => byId('gateway-settings-save')

/** The one wrapper of the section's end: the parent of Save, which holds the
 * restart note and none of the lines and fields above them. */
function wrapper(): HTMLElement {
  const end = save().parentElement!
  expect(
    end.contains(byId('gateway-settings-restart-note')),
    'the restart note shares the wrapper',
  ).toBe(true)
  for (const id of ['port-control', 'keepalive-time'])
    expect(
      end.contains(byId(`gateway-settings-${id}`)),
      `${id} stays outside the wrapper`,
    ).toBe(false)
  expect(
    within(end).queryByText(en('settings-gateway-settings-intro')),
    'the introduction stays outside the wrapper',
  ).toBeNull()
  return end
}

test('SL123.11: the restart note, Save and the public confirm group stand in one wrapper, in that order', async () => {
  await loaded()
  fireEvent.click(gw.getByRole('radio', { name: en('bind-all') }))
  await waitFor(() =>
    expect(save().getAttribute('aria-disabled')).not.toBe('true'),
  )
  fireEvent.click(save())
  await gw.findByRole('button', { name: en('settings-gateway-confirm-save') })
  const end = wrapper()
  const confirm = byId('gateway-settings-confirm')
  expect(end.contains(confirm), 'the confirm group').toBe(true)
  const order = [byId('gateway-settings-restart-note'), save(), confirm]
  for (let i = 1; i < order.length; i++)
    expect(
      order[i - 1]!.compareDocumentPosition(order[i]!) &
        Node.DOCUMENT_POSITION_FOLLOWING,
    ).toBeTruthy()
})

test('SL123.11: the status, the refusal alert and Sign in stand in the same wrapper', async () => {
  stubDialog()
  const put = held()
  await loaded({ settingsPut: (init) => put.answer(init) })
  fireEvent.change(byId('gateway-settings-port-control'), {
    target: { value: '23601' },
  })
  fireEvent.click(save())
  const status = await gw.findByText(en('save-saving'))
  expect(wrapper().contains(status), 'the status').toBe(true)
  put.resolve(reply(401, { key: 'session-required', args: [] }))
  const signIn = await gw.findByRole('button', { name: en('session-sign-in') })
  const end = wrapper()
  expect(end.contains(signIn), 'Sign in').toBe(true)
  expect(end.contains(within(end).getByRole('alert')), 'the alert').toBe(true)
})

test.each([
  ['an IPv4 URL', {}, 'http://10.1.2.3:23600/v1'],
  [
    'a long IPv6 URL',
    { urls: null, bind: null, effective: '[2001:db8:1234::5678]:23600' },
    'http://[2001:db8:1234::5678]:23600/v1',
  ],
])(
  'SL123.13: %s reads unchanged, with a wbr after each ".", ":" and "]" and nowhere else',
  async (_what, listen, url) => {
    await loaded({ settings: body(listen as Partial<SettingRow>) })
    const span = byId('settings-gateway-client-url')
    expect(span.textContent, 'a wbr adds no character').toBe(url)
    // The span as the browser breaks it: each wbr written as "|".
    const broken = (node: Node): string =>
      node.nodeName === 'WBR'
        ? '|'
        : node.nodeType === Node.TEXT_NODE
          ? node.textContent!
          : Array.from(node.childNodes).map(broken).join('')
    expect(broken(span)).toBe(url.replace(/[.:\]]/g, '$&|'))
  },
)
