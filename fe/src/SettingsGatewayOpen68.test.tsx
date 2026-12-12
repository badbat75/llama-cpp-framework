// fe/src/SettingsGatewayOpen68.test.tsx
// Brief 68 (fe/briefs/68-gateway-settings.md), slice NK4: the keyless warning
// on Settings > Gateway. "68 NK.n" is the brief's criterion n. NK.6 is a
// statement about a line GQ5a1 already removed, and NK.9 is the UX check:
// neither is a test here. Layout, the 40 px target and reflow are the UX
// check's, not jsdom's.
import {
  act,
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
const POLL = '/api/gateway/enabled'
const KEYS_PATH = '/api/gateway/keys'

const LAPTOP = {
  id: '3f2a9c01',
  name: 'laptop',
  created: 1765378800,
  createdBy: 'emiliano',
}
const OPENCODE = {
  id: '0b71de44',
  name: 'opencode',
  created: 1765271520,
  createdBy: 'anna',
}
const NEW_ID = '9c4d1e77'
const CREATED = { id: NEW_ID, key: `pai_${NEW_ID}_${'ab'.repeat(32)}` }

beforeEach(() => {
  startAt('#/')
  Element.prototype.scrollIntoView = () => {}
})

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The settings body with the gateway's unit at `enabled`, `open` as given. */
const body = (
  enabled: boolean,
  open?: string,
  listen: Record<string, unknown> = {},
): SettingsBody => ({
  ...SETTINGS,
  settings: {
    ...SETTINGS.settings,
    'gateway.listen': {
      ...SETTINGS.settings['gateway.listen']!,
      ...listen,
    },
  },
  gateway: {
    installed: true,
    enabled,
    state: enabled ? 'active' : 'inactive',
    ...(open === undefined ? {} : { open }),
  },
})

const unit = (enabled: boolean, open?: string) => body(enabled, open).gateway

/** The page with its Switch there. */
async function loaded(options: BffOptions = {}) {
  const bff = fakeBff({ settings: SETTINGS, ...options })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByRole('switch', {
    name: en('settings-gateway-title'),
  })
  return { bff, main }
}

const region = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('div#settings-gateway-open')

const regionOf = (main: HTMLElement): HTMLElement => {
  const el = region(main)
  expect(el, 'div#settings-gateway-open is on the page').not.toBeNull()
  return el!
}

const sw = (main: HTMLElement): HTMLInputElement =>
  within(main).getByRole('switch', {
    name: en('settings-gateway-title'),
  }) as HTMLInputElement

const createBtn = (main: HTMLElement): HTMLButtonElement | null =>
  main.querySelector<HTMLButtonElement>('button#settings-gateway-open-create')

const noteOf = (main: HTMLElement): HTMLElement | null =>
  main.querySelector<HTMLElement>('#settings-gateway-open-note')

const describedBy = (el: Element): string[] =>
  (el.getAttribute('aria-describedby') ?? '').split(/\s+/).filter(Boolean)

const TODAYS_DESCRIPTION = ['settings-gateway-state', 'settings-gateway-hint']

const activeId = (): string => document.activeElement?.id ?? ''

/** The page with its list read (two keys unless given). */
async function listed(options: BffOptions = {}) {
  const r = await loaded({
    gatewayKeys: () => reply(200, { keys: [LAPTOP, OPENCODE] }),
    ...options,
  })
  await within(r.main).findByRole('table', { name: en('gateway-keys-title') })
  return r
}

// ── NK.1: the region ────────────────────────────────────────────────────

test('68 NK.1: an installed gateway has one div#settings-gateway-open with role=status, empty when there is nothing to say', async () => {
  const { main } = await loaded({ settings: body(false, 'no') })
  const el = regionOf(main)
  expect(el.getAttribute('role')).toBe('status')
  expect(el.textContent?.trim(), 'empty').toBe('')
  expect(main.querySelectorAll('#settings-gateway-open')).toHaveLength(1)
})

test('68 NK.1: the region is right after the Switch lines, before the Value list', async () => {
  const { main } = await loaded({ settings: body(true, 'network') })
  const el = regionOf(main)
  const status = main.querySelector('#settings-gateway-status')!
  const list = main.querySelector('dl.assets')!
  expect(
    status.compareDocumentPosition(el) & Node.DOCUMENT_POSITION_FOLLOWING,
    'after the status line',
  ).toBeTruthy()
  expect(
    el.compareDocumentPosition(list) & Node.DOCUMENT_POSITION_FOLLOWING,
    'before the Value list',
  ).toBeTruthy()
})

test('68 NK.1: a gateway that is not installed has no region', async () => {
  const bff = fakeBff({
    settings: {
      ...SETTINGS,
      gateway: { installed: false, enabled: false, state: 'inactive' },
    },
  })
  void bff
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  navigate(HASH)
  const main = screen.getByRole('main')
  await within(main).findByText(en('settings-gateway-not-installed'))
  expect(region(main)).toBeNull()
})

test.each([['no'], [undefined], ['bogus']])(
  '68 NK.3: open %s leaves the region empty, on or off',
  async (open) => {
    const { main } = await loaded({ settings: body(true, open) })
    expect(regionOf(main).textContent?.trim()).toBe('')
    expect(main.querySelector('p.notice')).toBeNull()
    expect(createBtn(main)).toBeNull()
    expect(noteOf(main)).toBeNull()
  },
)

// ── NK.2: network and on ────────────────────────────────────────────────

test('68 NK.2: network and on, the region holds one Notice with the words, then the secondary Create a key button after it', async () => {
  const { main } = await loaded({ settings: body(true, 'network') })
  const el = regionOf(main)
  const notices = el.querySelectorAll('p.notice')
  expect(notices, 'one Notice').toHaveLength(1)
  expect(notices[0]!.querySelector('svg'), 'the icon').not.toBeNull()
  expect(notices[0]!.querySelectorAll('span'), 'one span of text').toHaveLength(
    1,
  )
  expect(notices[0]!.textContent).toContain(en('settings-gateway-open-network'))
  const btn = createBtn(main)
  expect(btn, 'the Create a key button').not.toBeNull()
  expect(btn!.textContent?.trim()).toBe(en('settings-gateway-open-create'))
  expect(btn!.classList.contains('secondary')).toBe(true)
  expect(btn!.classList.contains('danger'), 'a warning, not --danger').toBe(
    false,
  )
  expect(el.contains(btn)).toBe(true)
  expect(
    notices[0]!.compareDocumentPosition(btn!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'the button follows the Notice',
  ).toBeTruthy()
  expect(noteOf(main), 'no plain note beside the warning').toBeNull()
})

test("68 NK.2: the Switch description stays today's while the warning shows", async () => {
  const { main } = await loaded({ settings: body(true, 'network') })
  expect(describedBy(sw(main))).toEqual(TODAYS_DESCRIPTION)
})

// ── NK.3: loopback, and network while off ───────────────────────────────

test.each([[true], [false]])(
  "68 NK.3: loopback (switch on=%s) shows the calm note: one p.intro, no icon, no button, today's description",
  async (enabled) => {
    const { main } = await loaded({ settings: body(enabled, 'loopback') })
    const note = noteOf(main)
    expect(note, '#settings-gateway-open-note').not.toBeNull()
    expect(note!.tagName).toBe('P')
    expect(note!.classList.contains('intro')).toBe(true)
    expect(note!.textContent?.trim()).toBe(en('settings-gateway-open-loopback'))
    expect(note!.querySelector('svg'), 'no icon').toBeNull()
    expect(regionOf(main).contains(note)).toBe(true)
    expect(main.querySelector('p.notice')).toBeNull()
    expect(createBtn(main)).toBeNull()
    expect(describedBy(sw(main))).toEqual(TODAYS_DESCRIPTION)
  },
)

test('68 NK.3: network and off shows the plain line before the click, and the Switch is described by it last', async () => {
  const { main } = await loaded({ settings: body(false, 'network') })
  const note = noteOf(main)
  expect(note, '#settings-gateway-open-note').not.toBeNull()
  expect(note!.classList.contains('intro')).toBe(true)
  expect(note!.textContent?.trim()).toBe(
    en('settings-gateway-open-network-off'),
  )
  expect(note!.querySelector('svg'), 'no icon').toBeNull()
  expect(main.querySelector('p.notice'), 'no Notice yet').toBeNull()
  expect(createBtn(main), 'no button yet').toBeNull()
  expect(describedBy(sw(main))).toEqual([
    ...TODAYS_DESCRIPTION,
    'settings-gateway-open-note',
  ])
})

test('68 NK.3: turning the Switch on swaps the line for the warning inside the same region element', async () => {
  let on = false
  const { main } = await loaded({
    settings: () => reply(200, body(on, 'network')),
    gatewayPut: () => {
      on = true
      return reply(200, unit(true, 'network'))
    },
  })
  const before = regionOf(main)
  expect(noteOf(main)).not.toBeNull()
  fireEvent.click(sw(main))
  await waitFor(() => expect(createBtn(main)).not.toBeNull())
  expect(region(main), 'the same element').toBe(before)
  expect(noteOf(main), 'the line is gone').toBeNull()
  expect(before.querySelectorAll('p.notice')).toHaveLength(1)
  expect(describedBy(sw(main))).toEqual(TODAYS_DESCRIPTION)
})

// ── NK.4: it follows by itself ──────────────────────────────────────────

/** The fake clock for the page's own timers; fetch's streams stay real. */
function exactClock() {
  vi.useFakeTimers({
    toFake: [
      'setTimeout',
      'clearTimeout',
      'setInterval',
      'clearInterval',
      'Date',
    ],
  })
}

async function settle() {
  for (let i = 0; i < 6; i++)
    await act(async () => {
      await new Promise((resolve) => setImmediate(resolve))
    })
}

async function step(ms: number) {
  for (let left = ms; left > 0; left -= 500) {
    await act(async () => {
      await vi.advanceTimersByTimeAsync(Math.min(500, left))
    })
    await settle()
  }
}

/** The page on the fake clock, its polls answering `answers` in turn. */
async function onClock(
  arrival: SettingsBody,
  answers: (Record<string, unknown> | 'same')[],
) {
  let i = 0
  const bff = fakeBff({
    settings: arrival,
    gatewayEnabled: () => {
      const a = answers[Math.min(i, answers.length - 1)]!
      i += 1
      return reply(200, a === 'same' ? arrival.gateway : a)
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate(HASH)
  for (let k = 0; k < 10; k++) await settle()
  return { bff, main: screen.getByRole('main') }
}

test('68 NK.4: the poll answer that carries open clears the warning within one poll (a key made with pai key create)', async () => {
  const { main } = await onClock(body(true, 'network'), [unit(true, 'no')])
  expect(createBtn(main), 'the warning shows at arrival').not.toBeNull()
  await step(5000)
  expect(createBtn(main), 'gone after the poll').toBeNull()
  expect(regionOf(main).textContent?.trim()).toBe('')
})

test('68 NK.4: the poll answer brings the warning when the last key was deleted elsewhere', async () => {
  const { main } = await onClock(body(true, 'no'), [unit(true, 'network')])
  expect(createBtn(main)).toBeNull()
  await step(5000)
  expect(createBtn(main), 'the warning appears').not.toBeNull()
})

test('68 NK.4: a poll answer without open keeps the last known value', async () => {
  const { main } = await onClock(body(true, 'network'), [
    { installed: true, enabled: true, state: 'active' },
  ])
  await step(10000)
  expect(createBtn(main), 'still warned').not.toBeNull()
})

test("68 NK.4: the Switch's PUT 200 carrying open updates the region", async () => {
  let on = false
  const { main } = await loaded({
    settings: () => reply(200, body(on, 'network')),
    gatewayPut: () => {
      on = true
      return reply(200, unit(true, 'no'))
    },
  })
  expect(noteOf(main)).not.toBeNull()
  fireEvent.click(sw(main))
  await waitFor(() => expect(sw(main).getAttribute('aria-disabled')).toBeNull())
  await waitFor(() =>
    expect(regionOf(main).textContent?.trim(), 'the answer said no').toBe(''),
  )
})

test('68 NK.4: after the last key is deleted (204) one poll read runs at once and the warning appears', async () => {
  let open = 'no'
  const { bff, main } = await loaded({
    settings: body(true, 'no'),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
    gatewayKeyDelete: () => {
      open = 'network'
      return reply(204)
    },
    gatewayEnabled: () => reply(200, unit(true, open)),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  await quiet(bff)
  const reads = bff.to('GET', POLL).length
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('gateway-key-delete-row', 'opencode'),
    }),
  )
  const group = await within(main).findByRole('group', {
    name: en('gateway-key-delete-last-question', 'opencode', OPENCODE.id),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(bff.to('GET', POLL).length).toBe(reads + 1))
  await waitFor(() => expect(createBtn(main)).not.toBeNull())
})

test("68 NK.4: after Done on the new key's panel one poll read runs at once and the warning goes", async () => {
  let open = 'network'
  const { bff, main } = await loaded({
    settings: body(true, 'network'),
    gatewayKeys: () => reply(200, { keys: [] }),
    gatewayKeyCreate: () => {
      open = 'no'
      return reply(201, CREATED)
    },
    gatewayEnabled: () => reply(200, unit(true, open)),
  })
  await within(main).findByRole('button', { name: en('gateway-keys-new') })
  await quiet(bff)
  expect(createBtn(main), 'the warning shows first').not.toBeNull()
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  const name = await waitFor(() => {
    const el = main.querySelector<HTMLInputElement>('#gateway-key-name')
    expect(el).not.toBeNull()
    return el!
  })
  fireEvent.change(name, { target: { value: 'ci' } })
  fireEvent.click(
    within(main).getByRole('button', { name: en('create-button') }),
  )
  const done = await within(main).findByRole('button', {
    name: en('gateway-key-done'),
  })
  const reads = bff.to('GET', POLL).length
  fireEvent.click(done)
  await waitFor(() => expect(bff.to('GET', POLL).length).toBe(reads + 1))
  await waitFor(() => expect(createBtn(main)).toBeNull())
})

test('68 NK.4: the read after the last key delete is unconditional: a page that never had open still reads at once', async () => {
  const { bff, main } = await loaded({
    settings: body(true),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
    gatewayKeyDelete: () => reply(204),
    gatewayEnabled: () => reply(200, unit(true, 'network')),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  await quiet(bff)
  const reads = bff.to('GET', POLL).length
  const group = await lastGroup(main)
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() => expect(bff.to('GET', POLL).length).toBe(reads + 1))
  await waitFor(() => expect(createBtn(main)).not.toBeNull())
})

test('68 NK.4: the read after Done is unconditional: a page that never had open still reads at once', async () => {
  const { bff, main } = await loaded({
    settings: body(true),
    gatewayKeys: () => reply(200, { keys: [] }),
    gatewayKeyCreate: () => reply(201, CREATED),
    gatewayEnabled: () => reply(200, unit(true, 'no')),
  })
  await within(main).findByRole('button', { name: en('gateway-keys-new') })
  await quiet(bff)
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  const name = await waitFor(() => {
    const el = main.querySelector<HTMLInputElement>('#gateway-key-name')
    expect(el).not.toBeNull()
    return el!
  })
  fireEvent.change(name, { target: { value: 'ci' } })
  fireEvent.click(
    within(main).getByRole('button', { name: en('create-button') }),
  )
  const done = await within(main).findByRole('button', {
    name: en('gateway-key-done'),
  })
  const reads = bff.to('GET', POLL).length
  fireEvent.click(done)
  await waitFor(() => expect(bff.to('GET', POLL).length).toBe(reads + 1))
})

test('68 NK.4: nothing moves the focus when the region changes by itself', async () => {
  const { main } = await onClock(body(true, 'network'), [unit(true, 'no')])
  sw(main).focus()
  await step(5000)
  expect(createBtn(main)).toBeNull()
  expect(document.activeElement).toBe(sw(main))
})

// ── NK.5: Create a key ──────────────────────────────────────────────────

test("68 NK.5: pressing Create a key opens the keys card's form, scrolls it into view and focuses its name input", async () => {
  const scrolled: Element[] = []
  Element.prototype.scrollIntoView = function (this: Element) {
    scrolled.push(this)
  }
  const { main } = await listed({ settings: body(true, 'network') })
  expect(main.querySelector('#gateway-key-name')).toBeNull()
  fireEvent.click(createBtn(main)!)
  await waitFor(() => expect(activeId()).toBe('gateway-key-name'))
  expect(main.querySelector('form')).not.toBeNull()
  expect(scrolled.length, 'scrolled into view').toBeGreaterThan(0)
})

test('68 NK.5: with the form already open it only moves the focus there and never closes it', async () => {
  const { main } = await listed({ settings: body(true, 'network') })
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  const name = main.querySelector<HTMLInputElement>('#gateway-key-name')!
  fireEvent.change(name, { target: { value: 'half' } })
  ;(document.activeElement as HTMLElement | null)?.blur()
  fireEvent.click(createBtn(main)!)
  expect(main.querySelector('form'), 'still open').not.toBeNull()
  expect(
    main.querySelector<HTMLInputElement>('#gateway-key-name')!.value,
    'the typed name stays',
  ).toBe('half')
  expect(activeId()).toBe('gateway-key-name')
  fireEvent.click(createBtn(main)!)
  expect(
    main.querySelector('form'),
    'a second press never closes it',
  ).not.toBeNull()
})

test("68 NK.5: with the one-time panel showing the press moves the focus to the panel's Copy", async () => {
  const { main } = await listed({
    settings: body(true, 'network'),
    gatewayKeyCreate: () => reply(201, CREATED),
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('gateway-keys-new') }),
  )
  fireEvent.change(main.querySelector('#gateway-key-name')!, {
    target: { value: 'ci' },
  })
  fireEvent.click(
    within(main).getByRole('button', { name: en('create-button') }),
  )
  await within(main).findByRole('button', { name: en('gateway-key-done') })
  expect(createBtn(main), 'the warning is still up before Done').not.toBeNull()
  fireEvent.click(createBtn(main)!)
  expect(activeId()).toBe('gateway-key-copy')
  expect(
    main.querySelector('#gateway-key-copy'),
    'the panel stays',
  ).not.toBeNull()
})

test('68 NK.5: the Create a key button is the only focus move: arriving with the warning focuses nothing in the form', async () => {
  const { main } = await listed({ settings: body(true, 'network') })
  expect(activeId()).not.toBe('gateway-key-name')
  expect(main.querySelector('form')).toBeNull()
})

// ── NK.7: the last key's question ───────────────────────────────────────

const lastGroup = async (main: HTMLElement) => {
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('gateway-key-delete-row', 'opencode'),
    }),
  )
  return within(main).findByRole('group', {
    name: en('gateway-key-delete-last-question', 'opencode', OPENCODE.id),
  })
}

test('68 NK.7: one key left, the delete asks the last question and holds a triangle-alert Notice (network) between the question and the buttons', async () => {
  const { main } = await loaded({
    settings: body(true, undefined, { bind: 'all' }),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  const group = await lastGroup(main)
  expect(
    within(main).queryByText(
      en('gateway-key-delete-question', 'opencode', OPENCODE.id),
    ),
    "not today's question",
  ).toBeNull()
  const notice = group.querySelector<HTMLElement>('p.notice')
  expect(notice, 'a Notice in the group').not.toBeNull()
  expect(notice!.querySelector('svg'), 'the icon').not.toBeNull()
  expect(notice!.textContent).toContain(en('gateway-key-delete-last-network'))
  const buttons = within(group).getAllByRole('button')
  expect(buttons.length).toBeGreaterThan(0)
  expect(
    notice!.compareDocumentPosition(buttons[0]!) &
      Node.DOCUMENT_POSITION_FOLLOWING,
    'before the buttons',
  ).toBeTruthy()
  expect(
    describedBy(group).some((id) =>
      document.getElementById(id)?.contains(notice),
    ),
    "the Notice is in the group's description",
  ).toBe(true)
  const verb = within(group).getByRole('button', {
    name: en('confirm-delete'),
  })
  expect(verb.classList.contains('primary')).toBe(true)
  expect(verb.classList.contains('danger')).toBe(true)
})

test('68 NK.7: a saved address on localhost says the loopback consequence', async () => {
  const { main } = await loaded({
    settings: body(true, undefined, {
      bind: 'localhost',
      value: '127.0.0.1:23600',
      effective: '127.0.0.1:23600',
    }),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  const group = await lastGroup(main)
  const notice = group.querySelector('p.notice')
  expect(notice, 'a Notice in the group').not.toBeNull()
  expect(notice!.textContent).toContain(en('gateway-key-delete-last-loopback'))
  expect(notice!.textContent).not.toContain(
    en('gateway-key-delete-last-network'),
  )
})

test.each([
  ['10.1.2.3:23600', 'network'],
  ['127.0.0.1:23600', 'loopback'],
])(
  '68 NK.7: a row with no bind and effective %s says the %s consequence',
  async (effective, which) => {
    const { main } = await loaded({
      settings: body(true, undefined, {
        bind: null,
        port: null,
        value: effective,
        effective,
      }),
      gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
    })
    await within(main).findByRole('table', { name: en('gateway-keys-title') })
    const group = await lastGroup(main)
    expect(group.querySelector('p.notice')?.textContent).toContain(
      en(`gateway-key-delete-last-${which}`),
    )
  },
)

test('68 NK.7: the last question does not depend on the Switch (a gateway switched off still warns of the network)', async () => {
  const { main } = await loaded({
    settings: body(false, undefined, { bind: 'all' }),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  const group = await lastGroup(main)
  expect(group.querySelector('p.notice')?.textContent).toContain(
    en('gateway-key-delete-last-network'),
  )
})

test("68 NK.7 and NK.8: with two keys the delete confirm is today's, with no Notice", async () => {
  const { main } = await listed({ settings: body(true, 'no', { bind: 'all' }) })
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('gateway-key-delete-row', 'laptop'),
    }),
  )
  const group = await within(main).findByRole('group', {
    name: en('gateway-key-delete-question', 'laptop', LAPTOP.id),
  })
  expect(group.querySelector('p.notice')).toBeNull()
})

test('68 NK.7: the last question deletes with one DELETE of that key', async () => {
  const { bff, main } = await loaded({
    settings: body(true, undefined, { bind: 'all' }),
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
    gatewayKeyDelete: () => reply(204),
  })
  await within(main).findByRole('table', { name: en('gateway-keys-title') })
  const group = await lastGroup(main)
  fireEvent.click(
    within(group).getByRole('button', {
      name: en('confirm-delete'),
    }),
  )
  await waitFor(() =>
    expect(bff.to('DELETE', `${KEYS_PATH}/${OPENCODE.id}`)).toHaveLength(1),
  )
})

// ── The second review (GQ5a5) ───────────────────────────────────────────

test('68 GQ5a5 review S1: a poll read in flight when the last key delete gets its 204 does not stop the read after it, and the stale answer does not set open last', async () => {
  const stale = held()
  let polls = 0
  const arrival = body(true, 'no')
  const bff = fakeBff({
    settings: arrival,
    gatewayKeys: () => reply(200, { keys: [OPENCODE] }),
    gatewayKeyDelete: () => reply(204),
    gatewayEnabled: (init) => {
      polls += 1
      return polls === 1
        ? stale.answer(init)
        : Promise.resolve(reply(200, unit(true, 'network')))
    },
  })
  render(<App />)
  await screen.findByRole('button', { name: en('session-sign-out') })
  await quiet(bff)
  exactClock()
  navigate(HASH)
  for (let k = 0; k < 10; k++) await settle()
  const main = screen.getByRole('main')
  await step(5500)
  expect(polls, 'the poll read is in flight, held').toBe(1)
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('gateway-key-delete-row', 'opencode'),
    }),
  )
  await settle()
  const group = within(main).getByRole('group', {
    name: en('gateway-key-delete-last-question', 'opencode', OPENCODE.id),
  })
  fireEvent.click(
    within(group).getByRole('button', { name: en('confirm-delete') }),
  )
  await settle()
  expect(polls, 'one read after the 204 beside the held one').toBe(2)
  expect(
    createBtn(main),
    'the read after the delete says network',
  ).not.toBeNull()
  stale.resolve(reply(200, unit(true, 'no')))
  await settle()
  expect(
    createBtn(main),
    'the stale answer did not set open last',
  ).not.toBeNull()
})

test("68 GQ5a5 review D2a: the Switch's follow-up read changes open and the region updates at once, not at the poll", async () => {
  let on = false
  const { bff, main } = await loaded({
    settings: () => reply(200, body(on, on ? 'network' : 'no')),
    gatewayPut: () => {
      on = true
      return reply(200, { enabled: true, state: 'activating', open: 'no' })
    },
  })
  expect(regionOf(main).textContent?.trim(), 'empty at arrival').toBe('')
  const polls = bff.to('GET', POLL).length
  fireEvent.click(sw(main))
  await waitFor(() => expect(createBtn(main)).not.toBeNull(), {
    timeout: 4000,
  })
  expect(bff.to('GET', POLL), 'not the poll').toHaveLength(polls)
})
