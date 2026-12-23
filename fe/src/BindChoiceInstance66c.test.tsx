// fe/src/BindChoiceInstance66c.test.tsx
// Brief 66 (fe/briefs/66-bind-choice.md), slice 66c: the instance page's
// Address section takes the Bind choice and a Port field with a Dynamic box in
// place of the Host field (criteria BI, section 5), and the address links read
// the row's `bind` and `urls` (BI.11). "66c BI.n" is the brief's criterion n.
// The shared control is 66a's; the queries are limited to the Address section
// (test/bindSection.ts). The new English is in EN (test/bff.ts).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, beforeEach, describe, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  INTERFACES,
  quiet,
  reply,
  startAt,
  stubDialog,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type InterfaceRow,
  type ServerProfile,
} from './test/bff.ts'
import { section } from './test/bindSection.ts'

const ADDRESS_PUT = '/api/instances/default/address'
const RESTART = '/api/instances/default/restart'
const IFACES = '/api/node/interfaces'
const ALL = en('bind-all')
const ONLY = en('bind-some')
const LEGEND = en('bind-legend')
const DYNAMIC = en('instance-port-dynamic')

const address = section(en('instance-address-title'))

/** The loopback interface and eno1 holding only a private address. */
const PRIVATE_ONLY: InterfaceRow[] = [
  INTERFACES[0]!,
  {
    name: 'eno1',
    up: true,
    loopback: false,
    addresses: [{ ip: '192.168.50.210', scope: 'private' }],
  },
]

const POOL: InstanceProfile[] = [
  {
    id: 'default',
    name: 'Default profile',
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: ['default'],
  },
]
const SERVERS: ServerProfile[] = [
  { id: 'default', engine: 'llama.cpp', port: 8580, tags: [], instance: null },
]

/** The row of the BI.1 fixture: localhost, Dynamic, drawn port 8600. */
function item(state: string, over: Partial<Instance> = {}): Instance {
  return {
    id: 'default',
    engine: 'llama.cpp',
    label: 'Main',
    state,
    port: 8600,
    serverProfile: 'default',
    instanceProfile: 'default',
    hostname: null,
    bind: 'localhost',
    dynamicPort: true,
    urls: ['http://127.0.0.1:8600/'],
    removable: true,
    ...over,
  }
}

let dialogs: ReturnType<typeof stubDialog>
let current: Instance

beforeEach(() => {
  dialogs = stubDialog()
  startAt('#/instances/default')
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

/** The page as another machine's browser loads it. */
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
    }),
  )
}

/** The page with the Address section's Listens on group there. `current` is
 * what the list answers; a save's handler may change it. */
async function open(
  row: Instance,
  options: BffOptions = {},
  waitFor_: string = LEGEND,
) {
  current = row
  const bff = fakeBff({
    instances: () => reply(200, [current]),
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    interfaces: () => reply(200, PRIVATE_ONLY),
    ...options,
  })
  render(<App />)
  await address.findByRole('group', { name: waitFor_ })
  await waitFor(() =>
    expect(address.queryByText(en('bind-reading'))).toBeNull(),
  )
  return bff
}

const radio = (name: string) =>
  address.getByRole('radio', { name }) as HTMLInputElement
const box = (name: string) =>
  address.getByRole('checkbox', { name }) as HTMLInputElement
const dynamic = () => box(DYNAMIC)
const portGroup = () =>
  address.getByRole('group', { name: en('instance-address-port') })
const port = () => within(portGroup()).getByRole('textbox') as HTMLInputElement
const save = () =>
  address.getByRole('button', { name: en('instance-address-save') })

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}
const click = (el: HTMLElement) => fireEvent.click(el)
const type = (el: HTMLElement, value: string) =>
  fireEvent.change(el, { target: { value } })

function descOf(el: Element): string {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
    .join(' ')
}

const puts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('PUT', ADDRESS_PUT) as { body: Record<string, unknown> }[]
const restarts = (bff: { to: (m: string, p: string) => unknown[] }) =>
  bff.to('POST', RESTART)

/** The confirm group a text sits in. */
const groupOf = (text: string) =>
  address.getByText(text).closest('[role="group"]') as HTMLElement
const cancelOf = (g: HTMLElement) =>
  within(g).getByRole('button', { name: en('confirm-cancel') })

const QUESTION = () => en('instance-bind-restart-question')

// ── BI.1, BI.2: the section as loaded, Dynamic ──────────────────────────

test('66c BI.1: a row localhost + Dynamic shows Only these, localhost ticked, Dynamic ticked, the port input disabled at 8600 and the local reach line', async () => {
  await open(item('inactive'))
  expect(radio(ONLY).checked, 'Only these').toBe(true)
  expect(radio(ALL).checked, 'All').toBe(false)
  expect(box('localhost').checked, 'localhost').toBe(true)
  expect(dynamic().checked, 'Dynamic').toBe(true)
  expect(port().disabled, 'port disabled').toBe(true)
  expect(port().value).toBe('8600')
  expect(address.getByText(en('instance-address-local'))).toBeTruthy()
})

test('66c BI.1: the Host field and its hint are gone; the Port is a group named Port holding the Dynamic box and the input', async () => {
  await open(item('inactive'))
  expect(
    address.queryByRole('textbox', { name: 'Host' }),
    'no Host input',
  ).toBeNull()
  expect(address.queryByText(/127\.0\.0\.1 for this machine only/)).toBeNull()
  const g = portGroup()
  expect(within(g).getByRole('checkbox', { name: DYNAMIC })).toBe(dynamic())
  expect(within(g).getAllByRole('textbox')).toHaveLength(1)
})

test('66c BI.2: unticking Dynamic enables the input at 8600; ticking it back disables it and shows the row port again', async () => {
  await open(item('inactive'))
  click(dynamic())
  expect(port().disabled, 'enabled').toBe(false)
  expect(port().value).toBe('8600')
  type(port(), '8700')
  click(dynamic())
  expect(port().disabled, 'disabled again').toBe(true)
  expect(port().value, 'the row port').toBe('8600')
})

test('66c BI.2: Dynamic alone changed is a change: Save sends it', async () => {
  const bff = await open(item('inactive'))
  click(dynamic())
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({
    bind: 'localhost',
    port: 8600,
    dynamicPort: false,
  })
})

// ── BI.3: the body ──────────────────────────────────────────────────────

test('66c BI.3: Dynamic ticked sends port null and dynamicPort true, with the canonical bind and no hostname', async () => {
  const bff = await open(item('inactive'))
  click(box('eno1'))
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const body = puts(bff)[0]!.body
  expect(body).toEqual({
    bind: 'localhost, eno1',
    port: null,
    dynamicPort: true,
  })
  expect('hostname' in body, 'never hostname').toBe(false)
})

test('66c BI.3: Dynamic unticked sends the typed port as a number and dynamicPort false; All sends "all"', async () => {
  const bff = await open(item('inactive', { dynamicPort: false }))
  click(radio(ALL))
  type(port(), '8601')
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(puts(bff)[0]!.body).toEqual({
    bind: 'all',
    port: 8601,
    dynamicPort: false,
  })
})

// ── Page checks (2.2) ───────────────────────────────────────────────────

test('66c 2.2: Dynamic unticked with an empty port shows field-error-required on the port and sends nothing', async () => {
  const bff = await open(item('inactive', { dynamicPort: false }))
  type(port(), '')
  press(save())
  await address.findByText(en('field-error-required'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
  expect(port().getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff)).toHaveLength(0)
})

test.each(['80a', '0', '65536'])(
  '66c 2.2: the port %s shows field-error-port on the input and sends nothing',
  async (bad) => {
    const bff = await open(item('inactive', { dynamicPort: false }))
    type(port(), bad)
    press(save())
    await address.findByText(en('field-error-port'))
    await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
    expect(puts(bff)).toHaveLength(0)
  },
)

test('66c 2.2: Only these with nothing ticked shows bind-error-none on the localhost box and sends nothing', async () => {
  const bff = await open(item('inactive'))
  click(box('localhost'))
  press(save())
  await address.findByText(en('bind-error-none'))
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
  expect(box('localhost').getAttribute('aria-invalid')).toBe('true')
  expect(puts(bff)).toHaveLength(0)
})

test('66c 2.2: a Dynamic section ignores the port text: no port error with Dynamic ticked', async () => {
  const bff = await open(item('inactive'))
  click(box('eno1'))
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(address.queryByText(en('field-error-port'))).toBeNull()
})

// ── BI.4: a stopped instance ────────────────────────────────────────────

test('66c BI.4: a stopped instance saves at once, reads the list again and says instance-bind-saved with the re-read port and the choice words', async () => {
  const bff = await open(item('inactive'), {
    instanceAddress: () => {
      current = item('inactive', { bind: 'localhost, eno1', port: 8612 })
      return reply(200, { running: [], notConverged: [] })
    },
  })
  click(box('eno1'))
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await address.findByText(
    en('instance-bind-saved', '8612', `${en('bind-localhost')}, eno1`),
  )
  expect(restarts(bff)).toHaveLength(0)
})

test('66c BI.4: a save of All says the choice words bind-words-all', async () => {
  const bff = await open(item('inactive', { dynamicPort: false }), {
    instanceAddress: () => {
      current = item('inactive', {
        bind: 'all',
        dynamicPort: false,
        port: 8601,
      })
      return reply(200, { running: [], notConverged: [] })
    },
  })
  click(radio(ALL))
  type(port(), '8601')
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await address.findByText(
    en('instance-bind-saved', '8601', en('bind-words-all')),
  )
})

// ── BI.5: a running instance asks first ─────────────────────────────────

test('66c BI.5: a running instance with the choice changed opens the restart group: question with the display name, the verb and Cancel, Cancel focused, nothing sent', async () => {
  const bff = await open(item('active'))
  click(box('eno1'))
  press(save())
  await address.findByText(QUESTION())
  const g = groupOf(QUESTION())
  const verb = within(g).getByRole('button', {
    name: en('instance-bind-restart-confirm'),
  })
  expect(verb.className, 'primary').toContain('primary')
  await waitFor(() =>
    expect(document.activeElement, 'focus on Cancel').toBe(cancelOf(g)),
  )
  expect(puts(bff)).toHaveLength(0)
})

test('66c BI.5: Cancel closes the group, returns the focus to Save and sends nothing; the edits stay', async () => {
  const bff = await open(item('active'))
  click(box('eno1'))
  press(save())
  await address.findByText(QUESTION())
  click(cancelOf(groupOf(QUESTION())))
  await waitFor(() => expect(address.queryByText(QUESTION())).toBeNull())
  expect(document.activeElement, 'focus').toBe(save())
  expect(box('eno1').checked, 'edit kept').toBe(true)
  expect(puts(bff)).toHaveLength(0)
})

test('66c BI.5: Dynamic newly ticked on a running instance asks', async () => {
  const bff = await open(item('active', { dynamicPort: false }))
  click(dynamic())
  press(save())
  await address.findByText(QUESTION())
  expect(puts(bff)).toHaveLength(0)
})

test('66c BI.5: a typed port changed on a running instance asks', async () => {
  const bff = await open(item('active', { dynamicPort: false }))
  type(port(), '8601')
  press(save())
  await address.findByText(QUESTION())
  expect(puts(bff)).toHaveLength(0)
})

test('66c BI.5: unticking Dynamic alone (the port kept) on a running instance saves at once, with no question', async () => {
  const bff = await open(item('active'))
  click(dynamic())
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  expect(address.queryByText(QUESTION())).toBeNull()
  expect(puts(bff)[0]!.body).toEqual({
    bind: 'localhost',
    port: 8600,
    dynamicPort: false,
  })
})

// ── BI.6: Save and restart ──────────────────────────────────────────────

async function confirmRestart(bff: ReturnType<typeof fakeBff>) {
  click(box('eno1'))
  press(save())
  await address.findByText(QUESTION())
  const g = groupOf(QUESTION())
  click(
    within(g).getByRole('button', {
      name: en('instance-bind-restart-confirm'),
    }),
  )
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
}

test('66c BI.6: Save and restart sends one PUT, then (running names this id) one restart, the head saying run-restarting and no Saved line left in the section; the group is closed and the focus is on Save', async () => {
  const bff = await open(item('active'), {
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
  })
  await confirmRestart(bff)
  await waitFor(() => expect(restarts(bff)).toHaveLength(1))
  await waitFor(() =>
    expect(
      within(screen.getByRole('main')).getByText(en('run-restarting')),
    ).toBeTruthy(),
  )
  await waitFor(() => expect(address.queryByText(QUESTION())).toBeNull())
  expect(address.queryByText(/^Saved:/), 'no Saved line').toBeNull()
  expect(address.queryByText(QUESTION()), 'group closed').toBeNull()
  expect(document.activeElement, 'focus').toBe(save())
  expect(puts(bff)).toHaveLength(1)
})

test('66c BI.6: a 2xx whose running does not name this id sends no restart and says instance-bind-saved-same', async () => {
  const bff = await open(item('active'), {
    instanceAddress: () => reply(200, { running: [], notConverged: [] }),
  })
  await confirmRestart(bff)
  await address.findByText(
    en('instance-bind-saved-same', '8600', `${en('bind-localhost')}, eno1`),
  )
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
})

// ── BI.7: a stopped-at-click instance, unfit ────────────────────────────

test('66c BI.7: a stopped instance whose answer says it runs now sends no restart and says instance-bind-saved-restart', async () => {
  const bff = await open(item('inactive'), {
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
  })
  click(box('eno1'))
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  await address.findByText(
    en('instance-bind-saved-restart', '8600', `${en('bind-localhost')}, eno1`),
  )
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
})

test('66c BI.7: a notConverged row naming this instance sends no restart and says save-saved-unfit', async () => {
  const bff = await open(item('active'), {
    instanceAddress: () =>
      reply(200, {
        running: ['default'],
        notConverged: [
          { instance: 'default', key: 'model-profile-none', args: [] },
        ],
      }),
  })
  await confirmRestart(bff)
  await address.findByText(en('save-saved-unfit'))
  await quiet(bff)
  expect(restarts(bff)).toHaveLength(0)
})

// ── BI.8: a public address asks first ───────────────────────────────────

test('66c BI.8: a stopped instance with eno1 (public 2001:db8::7) ticked asks bind-public-question with bind-public-instance and the verb bind-confirm-save; nothing sent until the verb', async () => {
  const bff = await open(item('inactive'), {
    interfaces: () => reply(200, INTERFACES),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  click(box('eno1'))
  press(save())
  await address.findByText(en('bind-public-question'))
  const g = groupOf(en('bind-public-question'))
  expect(within(g).getByText(en('bind-public-instance', '2001:db8::7')))
  expect(puts(bff)).toHaveLength(0)
  await waitFor(() =>
    expect(document.activeElement, 'focus on Cancel').toBe(cancelOf(g)),
  )
  click(within(g).getByRole('button', { name: en('bind-confirm-save') }))
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
})

test('66c BI.8: a running instance choosing All on that machine asks with the restart question, the public Notice and the restart verb', async () => {
  const bff = await open(item('active'), {
    interfaces: () => reply(200, INTERFACES),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  click(radio(ALL))
  press(save())
  await address.findByText(QUESTION())
  const g = groupOf(QUESTION())
  expect(within(g).getByText(en('bind-public-instance', '2001:db8::7')))
  expect(
    within(g).getByRole('button', {
      name: en('instance-bind-restart-confirm'),
    }),
  )
  expect(puts(bff)).toHaveLength(0)
})

// ── BI.9: refusals ──────────────────────────────────────────────────────

async function refused(
  key: string,
  args: string[] = [],
  status = 422,
  row = item('inactive', { dynamicPort: false, bind: 'localhost, eno1' }),
) {
  const bff = await open(row, {
    instanceAddress: () => reply(status, { key, args, field: 'port' }),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  type(port(), '8601')
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  return bff
}

test('66c BI.9: bind-interface-unknown shows its text, marks and focuses the ticked box and reads the list again', async () => {
  const bff = await refused('bind-interface-unknown', ['eno1'])
  await address.findByText(en('api-bind-interface-unknown', 'eno1'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(box('eno1')))
  expect(box('eno1').getAttribute('aria-invalid')).toBe('true')
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
})

test('66c BI.9: bind-no-address shows its text on the choice and reads the list again', async () => {
  const bff = await refused('bind-no-address')
  await address.findByText(en('api-bind-no-address'))
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
  await waitFor(() => expect(bff.to('GET', IFACES)).toHaveLength(2))
})

test.each([
  ['bind-loopback-interface', 'api-bind-loopback-interface'],
  ['bind-invalid', 'api-bind-invalid'],
])('66c BI.9: %s shows its text on the choice', async (key, text) => {
  await refused(key)
  await address.findByText(en(text))
})

test('66c BI.9: invalid-port shows field-error-port on the port input', async () => {
  await refused('invalid-port')
  await address.findByText(en('field-error-port'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
  expect(port().getAttribute('aria-invalid')).toBe('true')
})

test.each([
  ['address-in-use', ['Other'], 409, en('api-address-in-use', 'Other')],
  ['gateway-port-in-use', [], 409, en('api-gateway-port-in-use')],
  ['bff-port-in-use', [], 409, en('api-bff-port-in-use')],
] as const)(
  '66c BI.9: %s shows its text on the port input',
  async (key, args, status, text) => {
    await refused(key, [...args], status)
    await address.findByText(text)
    await waitFor(() => expect(document.activeElement, 'focus').toBe(port()))
    expect(descOf(port())).toContain(text)
  },
)

test('66c BI.9: no-free-port shows instance-bind-no-free-port with the range on the Dynamic box, which takes the focus and the marks', async () => {
  await open(item('inactive', { bind: 'localhost, eno1' }), {
    instanceAddress: () =>
      reply(422, { key: 'no-free-port', args: ['23620', '23699'] }),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  type(port(), '8601')
  click(dynamic())
  click(dynamic())
  press(save())
  const text = en('instance-bind-no-free-port', '23620', '23699')
  await address.findByText(text)
  await waitFor(() => expect(document.activeElement, 'focus').toBe(dynamic()))
  expect(dynamic().getAttribute('aria-invalid')).toBe('true')
  expect(descOf(dynamic())).toContain(text)
})

test('66c BI.9: engine-ports-invalid shows its api- text on the Dynamic box', async () => {
  await open(item('inactive', { bind: 'localhost, eno1' }), {
    instanceAddress: () =>
      reply(422, { key: 'engine-ports-invalid', args: ['x'] }),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  click(box('localhost'))
  click(box('localhost'))
  press(save())
  const text = en('api-engine-ports-invalid', 'x')
  await address.findByText(text)
  await waitFor(() => expect(document.activeElement, 'focus').toBe(dynamic()))
})

test('66c BI.9: stale-revision shows save-rebased in the section alert, reads the list again and keeps the edits', async () => {
  let reads = 0
  const bff = await open(item('inactive'), {
    instances: () => {
      reads += 1
      return reply(200, [current])
    },
    instanceAddress: () => reply(409, { key: 'stale-revision', args: [] }),
  })
  await address.findByRole('checkbox', { name: 'eno1' })
  click(box('eno1'))
  const before = reads
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
  const text = await address.findByText(en('save-rebased'))
  expect(text.closest('[role="alert"]'), 'in an alert').not.toBeNull()
  await waitFor(() => expect(reads).toBeGreaterThan(before))
  expect(box('eno1').checked, 'edit kept').toBe(true)
})

test('66c BI.9: client-no-instance shows instance-gone in the alert', async () => {
  await open(item('inactive'), {
    instanceAddress: () => reply(404, { key: 'client-no-instance', args: [] }),
  })
  click(box('eno1'))
  press(save())
  const text = await address.findByText(en('instance-gone'))
  expect(text.closest('[role="alert"]')).not.toBeNull()
})

test('66c BI.9: a 401 shows the alert with Sign in', async () => {
  await open(item('inactive'), {
    instanceAddress: () => reply(401, { key: 'session-required', args: [] }),
  })
  click(box('eno1'))
  press(save())
  await address.findByText(en('session-ended-retry'))
  expect(address.getByRole('button', { name: en('session-sign-in') }))
})

// ── BI.10: an earlier address ───────────────────────────────────────────

test('66c BI.10: bind "" with hostname 0.0.0.0: no mode, the Notice instance-bind-legacy naming 0.0.0.0, Save with no mode shows bind-error-choose on the All radio', async () => {
  const bff = await open(
    item('inactive', { bind: '', hostname: '0.0.0.0', dynamicPort: false }),
  )
  expect(radio(ALL).checked).toBe(false)
  expect(radio(ONLY).checked).toBe(false)
  expect(address.getByText(en('instance-bind-legacy', '0.0.0.0')))
  expect(port().value).toBe('8600')
  press(save())
  await address.findByText(en('bind-error-choose'))
  await waitFor(() => expect(document.activeElement, 'focus').toBe(radio(ALL)))
  expect(puts(bff)).toHaveLength(0)
})

test('66c BI.10: bind "" with hostname null shows instance-bind-from-profile', async () => {
  await open(item('inactive', { bind: '', hostname: null }))
  expect(address.getByText(en('instance-bind-from-profile')))
  expect(address.queryByText(/earlier version/)).toBeNull()
})

test('66c BI.10: the legacy Notice goes after the first save', async () => {
  await open(item('inactive', { bind: '', hostname: '0.0.0.0' }), {
    instanceAddress: () => {
      current = item('inactive', { bind: 'localhost' })
      return reply(200, { running: [], notConverged: [] })
    },
  })
  click(radio(ONLY))
  click(box('localhost'))
  press(save())
  await address.findByText(/Saved: it listens on/)
  expect(address.queryByText(en('instance-bind-legacy', '0.0.0.0'))).toBeNull()
})

// ── BI.12: the interface read failed ────────────────────────────────────

test('66c BI.12: a failed read shows bind-read-failed and the button, the saved names ticked, and Save works', async () => {
  const bff = await open(item('inactive', { bind: 'localhost, eno1' }), {
    interfaces: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await address.findByText(en('bind-read-failed'))
  expect(address.getByRole('button', { name: en('bind-read-again') }))
  expect(box('eno1').checked, 'saved name kept').toBe(true)
  type(port(), '8601')
  click(dynamic())
  press(save())
  await waitFor(() => expect(puts(bff)).toHaveLength(1))
})

test('66c BI.12: Read again reads the list and puts the focus on the first enabled checkbox', async () => {
  let n = 0
  await open(item('inactive', { bind: 'localhost, eno1' }), {
    interfaces: () => {
      n += 1
      return n === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, PRIVATE_ONLY)
    },
  })
  await address.findByText(en('bind-read-failed'))
  press(address.getByRole('button', { name: en('bind-read-again') }))
  await waitFor(() => expect(descOf(box('eno1'))).toBe('192.168.50.210'))
  // The page focuses in an effect of that render, which drops the button first.
  await waitFor(() =>
    expect(document.activeElement, 'focus').toBe(box('localhost')),
  )
})

// ── BI.11: the address links ────────────────────────────────────────────

const linkOf = () =>
  screen
    .getByRole('main')
    .querySelector<HTMLAnchorElement>('.instance-header a[href^="http"]')

test('66c BI.11: bind all gives the page host and the row port', async () => {
  fromHost('gpu-box.lan')
  await open(
    item('active', {
      bind: 'all',
      dynamicPort: false,
      port: 8601,
      urls: ['http://192.168.50.210:8601/'],
    }),
  )
  await waitFor(() => expect(linkOf()).not.toBeNull())
  expect(linkOf()!.getAttribute('href')).toBe('http://gpu-box.lan:8601/')
})

test('66c BI.11: a page on loopback takes urls[0]', async () => {
  await open(
    item('active', {
      bind: 'localhost, eno1',
      urls: ['http://127.0.0.1:8600/', 'http://192.168.50.210:8600/'],
    }),
  )
  await waitFor(() => expect(linkOf()).not.toBeNull())
  expect(linkOf()!.getAttribute('href')).toBe('http://127.0.0.1:8600/')
})

test('66c BI.11: elsewhere the first url whose host is not loopback', async () => {
  fromHost('gpu-box.lan')
  await open(
    item('active', {
      bind: 'localhost, eno1',
      urls: ['http://127.0.0.1:8600/', 'http://192.168.50.210:8600/'],
    }),
  )
  await waitFor(() => expect(linkOf()).not.toBeNull())
  expect(linkOf()!.getAttribute('href')).toBe('http://192.168.50.210:8600/')
})

test('66c BI.11: localhost alone seen from elsewhere gives the sentence instance-address-local and no link', async () => {
  fromHost('gpu-box.lan')
  await open(item('active'))
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(main.querySelector('.instance-header')?.textContent).toContain(
      en('instance-address-local'),
    ),
  )
  expect(linkOf()).toBeNull()
})

test('66c BI.11: an interface bind with empty urls gives the sentence instance-address-none', async () => {
  await open(item('active', { bind: 'wlan0', urls: [] }))
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(main.querySelector('.instance-header')?.textContent).toContain(
      en('instance-address-none'),
    ),
  )
  expect(linkOf()).toBeNull()
})

test('66c BI.11: a row with bind "" keeps the hostname rule', async () => {
  fromHost('gpu-box.lan')
  await open(item('active', { bind: '', hostname: '10.0.0.9', urls: [] }))
  await waitFor(() => expect(linkOf()).not.toBeNull())
  expect(linkOf()!.getAttribute('href')).toBe('http://10.0.0.9:8600/')
})

// ── 66c review: the double submit (D1) and the lost restart (D2) ────────

describe('66c review', () => {
  const RUNNING = { running: ['default'], notConverged: [] }
  const verbOf = (g: HTMLElement, key: string) =>
    within(g).getByRole('button', { name: en(key) })

  test('66c review D1: two clicks on Save and restart while the PUT is held send one PUT and one restart (66c review D1)', async () => {
    const held = deferred()
    const bff = await open(item('active'), {
      instanceAddress: () => held.promise,
    })
    await confirmRestart(bff)
    const verb = verbOf(groupOf(QUESTION()), 'instance-bind-restart-confirm')
    // confirmRestart sent the first click
    click(verb)
    held.resolve(reply(200, RUNNING))
    await waitFor(() => expect(restarts(bff)).toHaveLength(1))
    await quiet(bff)
    expect(puts(bff), 'one PUT').toHaveLength(1)
    expect(restarts(bff), 'one restart').toHaveLength(1)
  })

  test('66c review D1: two clicks on the public-ask verb while the PUT is held send one PUT (66c review D1)', async () => {
    const held = deferred()
    const bff = await open(item('inactive'), {
      interfaces: () => reply(200, INTERFACES),
      instanceAddress: () => held.promise,
    })
    await address.findByRole('checkbox', { name: 'eno1' })
    click(box('eno1'))
    press(save())
    await address.findByText(en('bind-public-question'))
    const verb = verbOf(
      groupOf(en('bind-public-question')),
      'bind-confirm-save',
    )
    click(verb)
    click(verb)
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    held.resolve(reply(200, { running: [], notConverged: [] }))
    await quiet(bff)
    expect(puts(bff), 'one PUT').toHaveLength(1)
  })

  test('66c review D2: a head Stop in flight, then Save and restart answered 200: no restarting claim, the restart line shows and no restart is sent (66c review D2)', async () => {
    const put = deferred()
    const stop = deferred()
    const bff = await open(item('active'), {
      instanceAddress: () => put.promise,
      run: () => stop.promise,
    })
    await confirmRestart(bff)
    const main = screen.getByRole('main')
    click(within(main).getByRole('button', { name: en('run-stop') }))
    await waitFor(() =>
      expect(bff.to('POST', '/api/instances/default/stop')).toHaveLength(1),
    )
    put.resolve(reply(200, RUNNING))
    const words = `${en('bind-localhost')}, eno1`
    await address.findByText(en('instance-bind-saved-restart', '8600', words))
    expect(
      address.queryByText(/restarts to listen/),
      'no restarting claim',
    ).toBeNull()
    expect(restarts(bff), 'no restart sent').toHaveLength(0)
  })

  test('66c review D3: while the interface read is pending the localhost row, the reading line, the saved names ticked and Save below the choice show; the answer swaps the rows in (66c review D3)', async () => {
    const read = deferred()
    current = item('inactive', { bind: 'localhost, eno1' })
    fakeBff({
      instances: () => reply(200, [current]),
      instanceProfiles: POOL,
      serverProfiles: SERVERS,
      interfaces: () => read.promise,
    })
    render(<App />)
    // Save is the section's anchor: it must be there before the read answers.
    const saveButton = await address.findByRole('button', {
      name: en('instance-address-save'),
    })
    const choice = address.getByRole('group', { name: LEGEND })
    expect(choice, 'the choice is shown while pending').toBeTruthy()
    expect(
      within(choice).getByText('127.0.0.1, ::1'),
      'localhost line',
    ).toBeTruthy()
    expect(
      within(choice).getByText(en('bind-reading')),
      'reading line',
    ).toBeTruthy()
    expect(box('localhost').checked, 'localhost ticked').toBe(true)
    expect(box('eno1').checked, 'eno1 ticked').toBe(true)
    expect(
      choice.compareDocumentPosition(saveButton) &
        Node.DOCUMENT_POSITION_FOLLOWING,
      'Save below the choice',
    ).toBeTruthy()
    read.resolve(reply(200, PRIVATE_ONLY))
    await waitFor(() =>
      expect(address.queryByText(en('bind-reading'))).toBeNull(),
    )
    expect(box('eno1').checked, 'eno1 still ticked').toBe(true)
    expect(address.getByText('192.168.50.210')).toBeTruthy()
  })

  test('66c review D2: with the head idle, exactly one restart is sent and the section shows no Saved line (66c review D2)', async () => {
    const bff = await open(item('active'), {
      instanceAddress: () => reply(200, RUNNING),
    })
    await confirmRestart(bff)
    await waitFor(() => expect(restarts(bff)).toHaveLength(1))
    await quiet(bff)
    expect(address.queryByText(/^Saved:/), 'no Saved line').toBeNull()
    expect(restarts(bff)).toHaveLength(1)
  })
})

// ── A Dynamic save names the port the manager drew (the answer's `port`) ──

describe('66c Dynamic save: the status takes the answer port', () => {
  const OUTSIDE = { dynamicPort: false, port: 8581 }
  const WORDS = `${en('bind-localhost')}, eno1`

  test('a Dynamic save and restart on a running instance outside the pool sends the restart and shows no Saved line', async () => {
    const bff = await open(item('active', OUTSIDE), {
      instanceAddress: () =>
        reply(200, {
          running: ['default'],
          notConverged: [],
          bind: 'all',
          port: 23620,
        }),
    })
    click(dynamic())
    await confirmRestart(bff)
    await waitFor(() => expect(restarts(bff)).toHaveLength(1))
    await quiet(bff)
    expect(address.queryByText(/^Saved:/), 'no Saved line').toBeNull()
  })

  test('a Dynamic save made while stopped and running at the answer says the drawn port (restart)', async () => {
    const bff = await open(item('inactive', OUTSIDE), {
      instanceAddress: () =>
        reply(200, {
          running: ['default'],
          notConverged: [],
          bind: 'all',
          port: 23620,
        }),
    })
    click(dynamic())
    click(box('eno1'))
    press(save())
    await waitFor(() => expect(puts(bff)).toHaveLength(1))
    await address.findByText(en('instance-bind-saved-restart', '23620', WORDS))
    expect(
      address.queryByText(en('instance-bind-saved-restart', '8581', WORDS)),
    ).toBeNull()
  })

  test('a Dynamic save whose answer keeps the instance out of running says the drawn port (same)', async () => {
    const bff = await open(item('active', OUTSIDE), {
      instanceAddress: () =>
        reply(200, {
          running: [],
          notConverged: [],
          bind: 'all',
          port: 23620,
        }),
    })
    click(dynamic())
    await confirmRestart(bff)
    await address.findByText(en('instance-bind-saved-same', '23620', WORDS))
  })

  test.each([
    ['no port', {}],
    ['port 0', { port: 0 }],
    ['a fractional port', { port: 8600.5 }],
  ])(
    'a Dynamic save whose answer carries %s says the record port',
    async (_name, extra) => {
      const bff = await open(item('active', OUTSIDE), {
        instanceAddress: () =>
          reply(200, {
            running: [],
            notConverged: [],
            bind: 'all',
            ...extra,
          }),
      })
      click(dynamic())
      await confirmRestart(bff)
      await address.findByText(en('instance-bind-saved-same', '8581', WORDS))
    },
  )
})

describe('BL6p2: the restart question names no instance', () => {
  const TEXT =
    'Save the new address and restart it? It stops answering while it starts again and reloads its models.'

  async function ask(row: Instance) {
    const bff = await open(row)
    click(dynamic())
    press(save())
    const q = await address.findByText(/Save the new address and restart/)
    expect(puts(bff), 'nothing written before the ask').toHaveLength(0)
    return q.textContent ?? ''
  }

  test('an unlabelled running instance on 8581 asks without its old port', async () => {
    const text = await ask(
      item('active', { label: null, dynamicPort: false, port: 8581 }),
    )
    expect(text).toBe(TEXT)
    expect(text).not.toContain(':8581')
  })

  test('a labelled running instance asks without its label', async () => {
    const text = await ask(item('active', { dynamicPort: false, port: 8581 }))
    expect(text).toBe(TEXT)
    expect(text).not.toContain('Main')
  })
})

describe('BL6r: the restarting line goes at the click on Restart', () => {
  const RUNNING = { running: ['default'], notConverged: [] }

  // The restart's answer is held for the whole test: the line must not wait
  // for it. (The refused-restart guard is pinned by 66c review D2 above.)
  test('Restart chosen: once the restart POST is sent, the section shows no Saved line', async () => {
    const held = deferred()
    const bff = await open(item('active'), {
      instanceAddress: () => reply(200, RUNNING),
      run: () => held.promise,
    })
    await confirmRestart(bff)
    await waitFor(() => expect(restarts(bff)).toHaveLength(1))
    await quiet(bff)
    expect(address.queryByText(/^Saved:/), 'no Saved line').toBeNull()
  })
})
