// fe/src/BindChoice66a.test.tsx
// Brief 66 (fe/briefs/66-bind-choice.md), slice 66a: the shared Bind choice
// control, as the Gateway section shows it. Amended by 68 GQ5a (fe/briefs/
// 68-gateway-settings.md, section 8.1): the section moved from Settings >
// Network to Settings > Gateway ("Address and limits", ids `gateway-settings-*`),
// its one Save writes `PUT /api/settings/gateway` with the gateway row's
// revision and its saved lines are GQ.7's. "66a BC.n" is
// the brief's criterion n (section 3). The control is reached through the page
// that holds it: the Web UI's section (66b) and the instance's Address (66c) are
// not here. The brief's new English is written as the harness's EN map holds it
// (section 6); the reworded intro is the one literal here, since EN keeps the
// text the 36 and 62 suites read until the coder moves it.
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
import {
  before,
  deferred,
  en,
  fakeBff,
  gatewayRow,
  INTERFACES,
  navigate,
  quiet,
  reply,
  settingsWith,
  startAt,
  type BffOptions,
  type InterfaceRow,
  type SettingRow,
  type SettingsBody,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const HASH = '#/settings/gateway'
const GET = '/api/settings'
const IFACES = '/api/node/interfaces'
const PUT = '/api/settings/gateway'
const ALL = en('bind-all')
const ONLY = en('bind-some')
const LEGEND = en('bind-legend')
// 66b: the Web UI section holds a Bind choice too, so every query of this file
// is limited to the Gateway section (test/bindSection.ts).
const gw = section(en('settings-gateway-settings-title'))

/** The loopback interface, and eno1 holding only a private address: a choice
 * that includes eno1 needs no public confirm (brief 66 decision 5). */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

beforeEach(() => startAt('#/'))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The Gateway page's rows: the address in `gateway.listen` (the saved bind and
 * port, its revision) and the `gateway` row of the limits, whose revision (g1
 * for r1, g2 for r2) is the `expected` of the one Save (68 GQ.5). */
function row(
  over: Partial<SettingRow> = {},
  extra: Partial<SettingsBody> = {},
) {
  return settingsWith(
    {
      'gateway.listen': {
        bind: 'localhost',
        port: 23600,
        revision: 'r1',
        ...over,
      },
      gateway: gatewayRow({
        revision: (over.revision ?? 'r1').replace('r', 'g'),
      }) as Partial<SettingRow>,
    },
    extra,
  )
}

/** The app signed in, then the Gateway page, read at arrival. */
async function open(options: BffOptions = {}) {
  const bff = fakeBff({ settings: row(), ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  return { bff, main: screen.getByRole('main') }
}

/** The page once its read landed: the Listens on group is there. */
async function loaded(options: BffOptions = {}) {
  const r = await open(options)
  await gw.findByRole('group', { name: LEGEND })
  return r
}

const radio = (name: string) =>
  gw.getByRole('radio', { name }) as HTMLInputElement
const box = (name: string) =>
  gw.getByRole('checkbox', { name }) as HTMLInputElement
const port = () =>
  gw.getByRole('textbox', { name: en('settings-port') }) as HTMLInputElement
// The verb is Save, or Save and restart while the gateway runs (68 GQ.4).
const saveButton = () =>
  gw.getByRole('button', {
    name: new RegExp(
      `^(${en('settings-gateway-settings-save')}|${en('settings-gateway-settings-save-restart')})$`,
    ),
  })

/** The text of a control's description: its aria-describedby ids, joined. */
function descOf(el: Element): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

/** The PUT calls to the gateway's setting, as the fake logged them. */
function puts(bff: { to: (m: string, p: string) => unknown[] }) {
  return bff.to('PUT', PUT) as {
    body: { value: { bind: string; port: number }; expected: string }
  }[]
}

/** The object the page sent as `value` (brief 66 BC.6: the bff takes an object
 * for a Bind choice and writes the manager's text itself). */
const sent = (call: { body: { value: { bind: string; port: number } } }) =>
  call.body.value

/** A user types a new port and Save is clicked with the focus on it. */
function changePort(value: string) {
  fireEvent.change(port(), { target: { value } })
}
function clickSave() {
  const button = saveButton()
  button.focus()
  fireEvent.click(button)
}

// ── BC.1: the section and its read ──────────────────────────────────────

test('66a BC.1: the Gateway page reads the interfaces once at arrival', async () => {
  const { bff } = await loaded()
  await gw.findByRole('checkbox', { name: 'eno1' })
  expect(bff.to('GET', IFACES), 'one read').toHaveLength(1)
})

test('66a BC.1 (amended by 68 GQ.1): the Gateway section holds its heading, intro, the Listens on group, Port, the four limits and Save, in that order', async () => {
  await loaded()
  const heading = screen.getByRole('heading', {
    level: 2,
    name: en('settings-gateway-settings-title'),
  })
  const intro = gw.getByText(en('settings-gateway-settings-intro'))
  const group = gw.getByRole('group', { name: LEGEND })
  const field = port()
  const limits = [
    'settings-gateway-in-flight',
    'settings-gateway-queue-length',
    'settings-gateway-queue-wait',
    'settings-gateway-body-size',
  ].map((key) => gw.getByRole('textbox', { name: en(key) }))
  const save = saveButton()
  const order = [heading, intro, group, field, ...limits, save]
  for (let i = 1; i < order.length; i++)
    expect(before(order[i - 1]!, order[i]!), `item ${i} after ${i - 1}`).toBe(
      true,
    )
})

// ── BC.2: a saved choice of names ───────────────────────────────────────

test('66a BC.2: a saved choice of localhost and eno1 shows Only these, with localhost and eno1 ticked and wlan0 not', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  expect(radio(ONLY).checked, 'Only these').toBe(true)
  expect(radio(ALL).checked, 'All interfaces').toBe(false)
  expect(box('localhost').checked, 'localhost').toBe(true)
  expect(box('eno1').checked, 'eno1').toBe(true)
  expect(box('wlan0').checked, 'wlan0').toBe(false)
})

test('66a BC.2: each row line reads its addresses, public marked, link-local left out, down and no address', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  expect(descOf(box('localhost'))).toBe('127.0.0.1, ::1')
  expect(descOf(box('eno1'))).toBe('192.168.50.210, 2001:db8::7 (public)')
  expect(descOf(box('wlan0'))).toBe('down; no address now')
})

test('66a BC.2: a loopback interface gets no row of its own', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  expect(gw.queryByRole('checkbox', { name: 'lo' })).toBeNull()
})

test('66a BC.2: the port field holds the saved port', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1', port: 23600 }) })
  expect(port().value).toBe('23600')
})

// ── BC.3: All interfaces keeps the ticks ────────────────────────────────

test('66a BC.3: a row saved as all shows All interfaces checked and every checkbox disabled', async () => {
  await loaded({ settings: row({ bind: 'all' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  expect(radio(ALL).checked, 'All interfaces').toBe(true)
  for (const name of ['localhost', 'eno1', 'wlan0'])
    expect(box(name).disabled, name).toBe(true)
})

test('66a BC.3: choosing All keeps the ticks, and choosing Only these again enables them with the same ticks', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  fireEvent.click(radio(ALL))
  expect(box('eno1').disabled, 'disabled under All').toBe(true)
  expect(box('eno1').checked, 'tick kept under All').toBe(true)
  fireEvent.click(radio(ONLY))
  expect(box('eno1').disabled, 'enabled again').toBe(false)
  expect(box('eno1').checked, 'tick kept').toBe(true)
  expect(box('wlan0').checked, 'untick kept').toBe(false)
})

test('66a BC.3: each checkbox is named by its interface name alone, its line in the description', async () => {
  await loaded({ settings: row({ bind: 'localhost, eno1' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  const eno1 = gw.getByRole('checkbox', { name: 'eno1' })
  await waitFor(() => expect(descOf(eno1)).toContain('(public)'))
})

// A Windows friendly name has a space (brief 66 decision 7a); the ids built
// from the name must still be valid and the description must still resolve.
const ETHERNET_2: InterfaceRow = {
  name: 'Ethernet 2',
  up: true,
  loopback: false,
  addresses: [{ ip: '192.168.1.20', scope: 'private' }],
}

test('66a BC.3 (review D2): no id in the Gateway section holds whitespace, with an interface named Ethernet 2', async () => {
  const { main } = await loaded({
    interfaces: () =>
      reply(200, [INTERFACES[0]!, ETHERNET_2, PRIVATE_ONLY[1]!]),
    settings: row({ bind: 'localhost, Ethernet 2' }),
  })
  await gw.findByRole('checkbox', { name: 'Ethernet 2' })
  const group = gw.getByRole('group', { name: LEGEND })
  const withIds = [group, ...Array.from(group.querySelectorAll('[id]'))]
  expect(withIds.length, 'the section has ids').toBeGreaterThan(1)
  const spaced = withIds.map((el) => el.id).filter((id) => /\s/.test(id))
  expect(spaced, 'ids with whitespace').toEqual([])
  expect(main.querySelectorAll('[id]').length).toBeGreaterThan(0)
})

test('66a BC.3 (review D2): the Ethernet 2 checkbox is described by its address line', async () => {
  await loaded({
    interfaces: () =>
      reply(200, [INTERFACES[0]!, ETHERNET_2, PRIVATE_ONLY[1]!]),
    settings: row({ bind: 'localhost, Ethernet 2' }),
  })
  await gw.findByRole('checkbox', { name: 'Ethernet 2' })
  await waitFor(() =>
    expect(descOf(box('Ethernet 2')), 'its description').toContain(
      '192.168.1.20',
    ),
  )
})

// ── BC.4: the reach line follows the selection ──────────────────────────

test('66a BC.4: the reach line follows the selection, live, with no save', async () => {
  const { bff } = await loaded({ settings: row({ bind: 'localhost' }) })
  await gw.findByRole('checkbox', { name: 'eno1' })
  const local = en('instance-address-local')
  const network = en('bind-reach-network')
  expect(descOf(radio(ONLY)), 'localhost alone').toContain(local)
  fireEvent.click(box('eno1'))
  expect(descOf(radio(ONLY)), 'eno1 ticked').toContain(network)
  fireEvent.click(radio(ALL))
  expect(descOf(radio(ALL)), 'All').toContain(network)
  fireEvent.click(radio(ONLY))
  fireEvent.click(box('localhost'))
  fireEvent.click(box('eno1'))
  expect(descOf(radio(ONLY)), 'nothing ticked').not.toContain(network)
  expect(descOf(radio(ONLY)), 'nothing ticked').not.toContain(local)
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

// ── BC.5: a saved name the list lacks ───────────────────────────────────

test('66a BC.5: a saved name the list lacks shows as a ticked row saying it is not on this machine now', async () => {
  await loaded({ settings: row({ bind: 'eth9' }) })
  const eth9 = await gw.findByRole('checkbox', { name: 'eth9' })
  expect((eth9 as HTMLInputElement).checked, 'ticked').toBe(true)
  await waitFor(() => expect(descOf(eth9)).toBe(en('bind-iface-missing')))
})

test('66a BC.5: saving the missing name with a new port sends it as the bind', async () => {
  const { bff } = await loaded({ settings: row({ bind: 'eth9' }) })
  await gw.findByRole('checkbox', { name: 'eth9' })
  changePort('23601')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(puts(bff)[0]!)).toEqual({ bind: 'eth9', port: 23601 })
})

// ── BC.6: the body of the save ──────────────────────────────────────────

test('66a BC.6: ticking eno1 then localhost sends the canonical bind, localhost first, with the revision as expected', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: row({ bind: 'eno1' }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('localhost'))
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(puts(bff)[0]!)).toEqual({ bind: 'localhost, eno1', port: 23600 })
  expect(puts(bff)[0]!.body.expected).toBe('g1')
})

test('66a BC.6: All sends the bind all', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: row({ bind: 'localhost' }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(radio(ALL))
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(puts(bff)[0]!).bind).toBe('all')
})

test('66a BC.6: a clean section is Save aria-disabled and sends nothing', async () => {
  const { bff } = await loaded()
  await gw.findByRole('checkbox', { name: 'wlan0' })
  expect(saveButton().getAttribute('aria-disabled')).toBe('true')
  clickSave()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

// ── BC.7: the page's own checks ─────────────────────────────────────────

test('66a BC.7: Only these with nothing ticked shows the none error, focuses localhost marked invalid, and sends nothing', async () => {
  const { bff } = await loaded({ settings: row({ bind: 'localhost' }) })
  await gw.findByRole('checkbox', { name: 'wlan0' })
  fireEvent.click(box('localhost'))
  clickSave()
  const message = await gw.findByText(en('bind-error-none'))
  expect(message.closest('[role="alert"]'), 'an alert').not.toBeNull()
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
  expect(box('localhost').getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('66a BC.7: a port of 80a shows the port error on the port input and sends nothing', async () => {
  const { bff } = await loaded({ settings: row({ bind: 'localhost' }) })
  changePort('80a')
  clickSave()
  await gw.findByText(en('field-error-port'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

// ── BC.8: a public address asks first ───────────────────────────────────

/** Ticks eno1 (public on the default fixture) and clicks Save. */
async function askForPublic(options: BffOptions = {}) {
  const r = await loaded({ settings: row({ bind: 'localhost' }), ...options })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await gw.findByText(en('bind-public-question'))
  return r
}

test('66a BC.8: ticking the public eno1 and Save opens the confirm with its Notice and sends nothing yet', async () => {
  const { bff } = await askForPublic()
  expect(
    await gw.findByText(en('bind-public-gateway', '2001:db8::7')),
    'the Notice',
  ).toBeDefined()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('66a BC.8: the confirm opens with Cancel focused', async () => {
  await askForPublic()
  expect(document.activeElement, 'focus').toBe(
    gw.getByRole('button', { name: en('confirm-cancel') }),
  )
})

test('66a BC.8: Cancel closes the confirm, sends nothing and returns the focus to Save', async () => {
  const { bff } = await askForPublic()
  fireEvent.click(gw.getByRole('button', { name: en('confirm-cancel') }))
  expect(gw.queryByText(en('bind-public-question')), 'closed').toBeNull()
  expect(document.activeElement, 'focus back').toBe(saveButton())
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('66a BC.8: Escape closes the confirm and sends nothing', async () => {
  const { bff } = await askForPublic()
  fireEvent.keyDown(document.activeElement ?? document, { key: 'Escape' })
  expect(gw.queryByText(en('bind-public-question')), 'closed').toBeNull()
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('66a BC.8: choosing All on a machine with a public address asks the same question', async () => {
  const { bff } = await loaded({ settings: row({ bind: 'localhost' }) })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(radio(ALL))
  clickSave()
  await gw.findByText(en('bind-public-question'))
  expect(puts(bff), 'nothing sent').toHaveLength(0)
})

test('66a BC.8: the confirm verb sends the save', async () => {
  const { bff } = await askForPublic()
  fireEvent.click(
    gw.getByRole('button', { name: en('settings-gateway-confirm-save') }),
  )
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(puts(bff)[0]!)).toEqual({ bind: 'localhost, eno1', port: 23600 })
})

test('66a BC.8: a choice of a private-only interface saves at once, without the question', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: row({ bind: 'localhost' }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(gw.queryByText(en('bind-public-question')), 'no question').toBeNull()
})

// ── BC.9: the saved line ────────────────────────────────────────────────

/** A save of eno1 on the private-only list; the read after it answers the
 * new row and a gateway unit in `state`. */
function savedWith(state: string): BffOptions {
  let reads = 0
  const unit = { installed: true, enabled: true, state }
  return {
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () => reply(204),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? row({}, { gateway: unit })
          : row({ bind: 'localhost, eno1', revision: 'r2' }, { gateway: unit }),
      )
    },
  }
}

test('66a BC.9 (amended by 68 GQ.7): after a 204 the section reads the settings again and says the gateway is restarting when it is running', async () => {
  const { bff } = await loaded(savedWith('active'))
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-restarting'))
  expect(bff.to('GET', GET), 'read again').toHaveLength(2)
})

test('66a BC.9 (amended by 68 GQ.7): after a 204 the section says the gateway is not running when its unit is inactive', async () => {
  await loaded(savedWith('inactive'))
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(box('eno1'))
  clickSave()
  await gw.findByText(en('settings-gateway-settings-saved-stopped'))
})

test('66a BC.9: a 204 whose read-back fails reads the row again, so the next save sends the fresh revision (brief 66 review)', async () => {
  let written = false
  let readFailed = false
  const { bff } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settingsPut: () => {
      written = true
      return reply(204)
    },
    settings: () => {
      if (!written) return reply(200, row())
      // The read after the 204 fails once; the reread answers the saved row
      // with its new revision.
      if (!readFailed) {
        readFailed = true
        return reply(503, { key: 'client-unavailable', args: [] })
      }
      return reply(200, row({ port: 23601, revision: 'r2' }))
    },
  })
  changePort('23601')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body.expected, 'first save carries g1').toBe('g1')
  // The section's reread (the third GET) must land before the next save reads
  // its base; the flush lets its answer reach the section's state.
  await waitFor(() => expect(bff.to('GET', GET)).toHaveLength(3))
  await quiet(bff)
  changePort('23602')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(2))
  expect(sent(puts(bff)[1]!), 'second save port').toEqual({
    bind: 'localhost',
    port: 23602,
  })
  expect(puts(bff)[1]!.body.expected, 'the fresh revision, not g1').toBe('g2')
})

// ── BC.10: refusals ─────────────────────────────────────────────────────

/** A save refused with `key` (and `field`) on the private-only list, the
 * choice being localhost and eno1 and the port moved to `to`. */
async function refused(
  key: string,
  args: string[],
  field: string,
  to = '23601',
  extra: BffOptions = {},
) {
  const r = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: row({ bind: 'localhost, eno1' }),
    settingsPut: () => reply(422, { key, args, field }),
    ...extra,
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  changePort(to)
  clickSave()
  return r
}

// Amended by 66b (PLAN: the 66a review): the refusal marks the ticked box its
// args[0] names, not the first ticked one (66b BW.6 pins the two-box case).
test('66a BC.10 (amended by 66b): a refused interface name shows its text, marks the box it names and reads the list again', async () => {
  const { bff } = await refused('bind-interface-unknown', ['eno1'], 'bind')
  await gw.findByText(en('api-bind-interface-unknown', 'eno1'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(box('eno1')))
  expect(box('eno1').getAttribute('aria-invalid')).toBe('true')
  expect(box('localhost').getAttribute('aria-invalid')).toBeNull()
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
})

test('66a BC.10: a refused choice with no address shows its text, marks the first ticked box and reads the list again', async () => {
  const { bff } = await refused('bind-no-address', [], 'bind')
  await gw.findByText(en('api-bind-no-address'))
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
})

test.each([
  ['bind-loopback-interface', 'api-bind-loopback-interface'],
  ['bind-invalid', 'api-bind-invalid'],
])(
  '66a BC.10: the refusal %s shows its text on the choice',
  async (key, text) => {
    await refused(key, [], 'bind')
    await gw.findByText(en(text))
  },
)

test('66a BC.10: a port outside 1024 to 65535 shows the range text on the port input', async () => {
  await refused('node-listen-invalid', [], 'port', '80')
  await gw.findByText(en('settings-port-out-of-range'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
  expect(port().getAttribute('aria-invalid')).toBe('true')
})

test('66a BC.10: a port in the engine range shows its text on the port input', async () => {
  await refused('node-port-in-engine-range', ['23601', '23620-23699'], 'port')
  await gw.findByText(
    en('api-node-port-in-engine-range', '23601', '23620-23699'),
  )
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
})

test('66a BC.10: a port nothing can listen on shows the unavailable text with the port sent', async () => {
  await refused('node-listen-unavailable', [], 'port')
  await gw.findByText(en('settings-bind-unavailable', '23601'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
})

test('66a BC.10: a port another service holds shows its text on the port input', async () => {
  await refused('bff-port-in-use', [], 'port')
  await gw.findByText(en('api-bff-port-in-use'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
})

test('66a BC.10: a 409 reads the section again and offers the fresh value with Use this value', async () => {
  let reads = 0
  const { main } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? row({ bind: 'localhost, eno1' })
          : row({ bind: 'localhost, eno1', port: 23605, revision: 'r2' }),
      )
    },
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  changePort('23601')
  clickSave()
  await gw.findByRole('button', { name: /^Use this value/ })
  expect(main.textContent, 'the fresh value').toContain(
    en(
      'field-changed-elsewhere',
      en('bind-clash-value', '23605', 'localhost, eno1'),
    ),
  )
})

/** A save refused 409 with the fresh row `fresh`; the clash line's text. */
async function clashLineAfter409(fresh: Partial<SettingRow>): Promise<string> {
  let reads = 0
  await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: () => {
      reads += 1
      return reply(
        200,
        reads === 1 ? row({ bind: 'localhost, eno1' }) : row(fresh),
      )
    },
    settingsPut: () => reply(409, { key: 'node-setting-changed', args: [] }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  changePort('23601')
  clickSave()
  await gw.findByRole('button', { name: /^Use this value/ })
  return document.querySelector('.field-elsewhere')?.textContent ?? ''
}

test('66a BC.10 (review D1): a fresh row with no port never shows null in the clash line', async () => {
  const line = await clashLineAfter409({
    bind: 'localhost, eno1',
    port: null,
    revision: 'r2',
  })
  expect(line, 'the clash line').not.toBe('')
  expect(line, 'the clash line').not.toContain('null')
})

test('66a BC.10 (review D1): a fresh row with no bind never shows a bare "on" in the clash line', async () => {
  const line = await clashLineAfter409({
    bind: null,
    port: 23605,
    revision: 'r2',
  })
  expect(line, 'the clash line').not.toBe('')
  expect(line, 'the clash line').not.toMatch(/\bon\s*\.$/)
  expect(line, 'the clash line').not.toContain('null')
})

// ── BC.11: the interface read failed ────────────────────────────────────

test('66a BC.11: a failed interface read shows its line and Read again, keeps the saved names ticked, and Save still writes', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(503, { key: 'client-unavailable', args: [] }),
    settings: row({ bind: 'localhost, eno1' }),
  })
  await gw.findByText(en('bind-read-failed'))
  expect(
    gw.getByRole('button', { name: en('bind-read-again') }),
    'Read again',
  ).toBeDefined()
  expect(box('eno1').checked, 'saved name kept ticked').toBe(true)
  changePort('23601')
  clickSave()
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(sent(puts(bff)[0]!)).toEqual({ bind: 'localhost, eno1', port: 23601 })
})

test('66a BC.11: Read again shows the rows and puts the focus on the first enabled checkbox', async () => {
  let reads = 0
  await loaded({
    interfaces: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, INTERFACES)
    },
    settings: row({ bind: 'localhost, eno1' }),
  })
  await gw.findByText(en('bind-read-failed'))
  fireEvent.click(gw.getByRole('button', { name: en('bind-read-again') }))
  await gw.findByRole('checkbox', { name: 'wlan0' })
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
})

// ── Designer review of 66a (focus, pending state, verb, client URL) ─────

test('66a BC.10 (designer review): a refusal naming the saved eno1 keeps the focus on its box after the re-read', async () => {
  const { bff } = await refused(
    'bind-interface-unknown',
    ['eno1'],
    'bind',
    '23601',
    {
      settings: row({ bind: 'eno1' }),
    },
  )
  await gw.findByText(en('api-bind-interface-unknown', 'eno1'))
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
  await waitFor(() =>
    expect(document.activeElement, 'focus after the re-read').toBe(box('eno1')),
  )
  expect(box('eno1').getAttribute('aria-invalid'), 'marked').toBe('true')
})

test('66a BC.10 (designer review): a bind refusal under All interfaces marks and focuses the All radio, not a ticked box', async () => {
  const { bff } = await loaded({
    interfaces: () => reply(200, PRIVATE_ONLY),
    settings: row({ bind: 'localhost, eno1' }),
    settingsPut: () =>
      reply(422, {
        key: 'bind-interface-unknown',
        args: ['eno1'],
        field: 'bind',
      }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  fireEvent.click(radio(ALL))
  clickSave()
  await gw.findByText(en('api-bind-interface-unknown', 'eno1'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(radio(ALL)))
  expect(radio(ALL).getAttribute('aria-invalid'), 'marked').toBe('true')
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
  expect(document.activeElement, 'focus after the re-read').toBe(radio(ALL))
})

test('66a BC.11 (designer review): while the list is re-read, the saved names stay ticked with no address line', async () => {
  let reads = 0
  const later = deferred()
  await loaded({
    interfaces: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : later.promise
    },
    settings: row({ bind: 'localhost, eno1' }),
  })
  await gw.findByText(en('bind-read-failed'))
  fireEvent.click(gw.getByRole('button', { name: en('bind-read-again') }))
  await gw.findByText(en('bind-reading'))
  expect(box('localhost').checked, 'localhost kept ticked').toBe(true)
  expect(box('eno1').checked, 'saved eno1 kept ticked').toBe(true)
  expect(descOf(box('eno1')), 'no address line while pending').toBe('')
  later.resolve(reply(200, INTERFACES))
  await gw.findByRole('checkbox', { name: 'wlan0' })
})

test('66a BC.11 (designer review): Read again keeps the focus on its button while the read is pending, then moves it to the first box', async () => {
  let reads = 0
  const later = deferred()
  await loaded({
    interfaces: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : later.promise
    },
    settings: row({ bind: 'localhost, eno1' }),
  })
  await gw.findByText(en('bind-read-failed'))
  const again = gw.getByRole('button', { name: en('bind-read-again') })
  again.focus()
  fireEvent.click(again)
  await gw.findByText(en('bind-reading'))
  expect(document.activeElement, 'focus while pending').toBe(again)
  later.resolve(reply(200, INTERFACES))
  await gw.findByRole('checkbox', { name: 'wlan0' })
  await waitFor(() =>
    expect(document.activeElement, 'focus once answered').toBe(
      box('localhost'),
    ),
  )
})

test('66a BC.8 (designer review): the public confirm names its verb Save with public address, and holds no second Save', async () => {
  await askForPublic()
  const group = screen
    .getByText(en('bind-public-question'))
    .closest('[role="group"]') as HTMLElement | null
  expect(group, 'the confirm group').not.toBeNull()
  const verb = within(group!).getByRole('button', {
    name: 'Save with public address',
  })
  expect(verb.textContent, 'the verb text').toBe('Save with public address')
  expect(
    within(group!).queryByRole('button', { name: 'Save' }),
    'no second Save',
  ).toBeNull()
})

/** The Settings > Gateway page as a browser on `hostname` loads it. */
function loadedGatewayFrom(hostname: string, urls: string[]) {
  startAt('#/settings/gateway')
  const real = window.location
  vi.stubGlobal(
    'location',
    new Proxy(real, {
      get(target, key) {
        if (key === 'hostname') return hostname
        const value = Reflect.get(target, key) as unknown
        return typeof value === 'function' ? value.bind(target) : value
      },
    }),
  )
  fakeBff({
    settings: settingsWith({
      'gateway.listen': {
        revision: 'r1',
        bind: 'localhost, eno1',
        port: 23600,
        urls,
      },
    }),
  })
  render(<App />)
}

test('66a BC.12 (designer review): on another machine the Client base URL is the first non-loopback url of urls', async () => {
  loadedGatewayFrom('192.168.50.5', [
    'http://127.0.0.1:23600/',
    'http://192.168.50.210:23600/',
    'http://[2001:db8::7]:23600/',
  ])
  await screen.findByRole('button', { name: en('session-sign-out') })
  await waitFor(() =>
    expect(
      document.getElementById('settings-gateway-client-url')?.textContent,
    ).toBe('http://192.168.50.210:23600/v1'),
  )
})

test('66a BC.12 (designer review): on the loopback page the Client base URL keeps urls[0]', async () => {
  loadedGatewayFrom('localhost', [
    'http://127.0.0.1:23600/',
    'http://192.168.50.210:23600/',
  ])
  await screen.findByRole('button', { name: en('session-sign-out') })
  await waitFor(() =>
    expect(
      document.getElementById('settings-gateway-client-url')?.textContent,
    ).toBe('http://127.0.0.1:23600/v1'),
  )
})

test('66a BC.10: a refusal of an unsaved eno1 keeps its row, its tick and the focus through the re-read (66a review D1)', async () => {
  let reads = 0
  const later = deferred()
  const { bff } = await loaded({
    interfaces: () => {
      reads += 1
      return reads === 1 ? reply(200, PRIVATE_ONLY) : later.promise
    },
    settings: row({ bind: 'localhost' }),
    settingsPut: () =>
      reply(422, {
        key: 'bind-interface-unknown',
        args: ['eno1'],
        field: 'bind',
      }),
  })
  fireEvent.click(await gw.findByRole('checkbox', { name: 'eno1' }))
  clickSave()
  await gw.findByText(en('api-bind-interface-unknown', 'eno1'))
  await gw.findByText(en('bind-reading'))
  expect(box('eno1').checked, 'ticked while the read is pending').toBe(true)
  expect(document.activeElement, 'focus while pending').toBe(box('eno1'))
  later.resolve(reply(200, PRIVATE_ONLY))
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
  await waitFor(() =>
    expect(document.activeElement, 'focus once the read lands').toBe(
      box('eno1'),
    ),
  )
  expect(box('eno1').checked, 'ticked once the read lands').toBe(true)
  expect(box('eno1').getAttribute('aria-invalid'), 'marked').toBe('true')
})

test('66a BC.11 (designer review): a refusal then a failed re-read keeps the ticked, unsaved eno1 row, its focus, its mark and the reach line', async () => {
  let reads = 0
  const { bff } = await loaded({
    interfaces: () => {
      reads += 1
      return reads === 1
        ? reply(200, PRIVATE_ONLY)
        : reply(503, { key: 'client-unavailable', args: [] })
    },
    settings: row({ bind: 'localhost' }),
    settingsPut: () =>
      reply(422, { key: 'bind-no-address', args: [], field: 'bind' }),
  })
  fireEvent.click(box('localhost'))
  fireEvent.click(await gw.findByRole('checkbox', { name: 'eno1' }))
  clickSave()
  await gw.findByText(en('api-bind-no-address'))
  await gw.findByText(en('bind-read-failed'))
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
  const eno1 = gw.queryByRole('checkbox', {
    name: 'eno1',
  }) as HTMLInputElement | null
  expect(eno1, 'the ticked eno1 row after the failed re-read').not.toBeNull()
  expect(eno1!.checked, 'eno1 ticked').toBe(true)
  expect(eno1!.getAttribute('aria-invalid'), 'eno1 marked').toBe('true')
  expect(document.activeElement, 'focus on eno1').toBe(eno1)
  expect(descOf(radio(ONLY)), 'reach line of the ticked choice').toContain(
    en('bind-reach-network'),
  )
})

test('66a BC.2 (designer review): an address line breaks after each dot as well as after each colon and bracket', async () => {
  await loaded({
    interfaces: () =>
      reply(200, [
        INTERFACES[0]!,
        {
          name: 'eno1',
          up: true,
          loopback: false,
          addresses: [
            { ip: '192.168.50.210', scope: 'private' },
            { ip: 'fd12:3456:789a:1::abcd', scope: 'private' },
          ],
        },
      ]),
    settings: row({ bind: 'localhost, eno1' }),
  })
  await gw.findByRole('checkbox', { name: 'eno1' })
  const lineOf = () => {
    const [lineId] = (box('eno1').getAttribute('aria-describedby') ?? '').split(
      /\s+/,
    )
    return document.getElementById(lineId ?? '')
  }
  await waitFor(() =>
    expect(lineOf()?.textContent, 'the line text').toBe(
      '192.168.50.210, fd12:3456:789a:1::abcd',
    ),
  )
  const line = lineOf()
  expect(line?.innerHTML, 'break points').toBe(
    '192.<wbr>168.<wbr>50.<wbr>210, fd12:<wbr>3456:<wbr>789a:<wbr>1:<wbr>:<wbr>abcd',
  )
})
