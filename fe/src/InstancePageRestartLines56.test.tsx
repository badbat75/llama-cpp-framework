// Brief 56, section 2b (fe/briefs/56-restart-offer-clears.md): the instance
// page's two "restart it to apply" lines, `instance-profile-switched-restart`
// (the Instance profile section) and `instance-bind-saved-restart` (the
// Address section), end once a Start, Stop or Restart of the page's head is
// sent (2xx). RO.13 to RO.16. The page's other lines and its Notice rows stay.
// Beside InstanceProfiles5.test.tsx, which pins the two lines as they are
// written today. Since 66c (BI.7) the address line is `instance-bind-saved-restart`,
// written by a save made while the instance was stopped whose answer says it
// runs now: the tests save stopped, and the instance is active again when the
// head's Restart is needed (the answer's handler turns the row, or the test
// does, as a list read would show it).
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { act } from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  deferred,
  fakeBff,
  INTERFACES,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type Instance,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'

/** The strings file's text of `key`, `{n}` filled; `[key]` when it has none. */
function words(key: string, ...args: string[]): string {
  const text = (strings as Record<string, string>)[key] ?? `[${key}]`
  return text.replace(
    /\{(\d+)\}/g,
    (whole, n: string) => args[Number(n)] ?? whole,
  )
}

/** The instance, in the state the test needs: Restart is switched off for an
 *  inactive one, Start for an active one (run.ts `inactiveIn`). Its record is
 *  converted (66c BI.10: no legacy Notice); `port` is the one the list shows. */
function item(state: 'active' | 'inactive', port = 8100): Instance {
  return {
    id: 'default',
    engine: 'llama.cpp',
    state,
    port,
    serverProfile: 'default',
    instanceProfile: 'default',
    hostname: null,
    bind: port === 8100 ? 'localhost' : 'all',
    dynamicPort: false,
    urls: [],
    removable: true,
  }
}

const POOL: InstanceProfile[] = [
  {
    id: 'default',
    name: 'Default profile',
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: ['default'],
  },
  {
    id: 'coder',
    name: 'Coder profile',
    server: 'default',
    models: ['Qwen3-27B'],
    usedBy: [],
  },
]

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const PROFILE_PUT = '/api/instances/default/profile'
const ADDRESS_PUT = '/api/instances/default/address'
const SWITCHED_TO_CODER = () =>
  words('instance-profile-switched-restart', 'Coder profile')
const SAVED_ADDRESS = () =>
  words('instance-bind-saved-restart', '8581', words('bind-words-all'))

afterEach(() => {
  cleanup()
  vi.useRealTimers()
  startAt('')
})

function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

/** The page with its head read: the Start, Stop and Restart buttons are there. */
async function pageLoaded(
  options: BffOptions & { state: 'active' | 'inactive' | 'starts' },
) {
  const { state, ...rest } = options
  startAt('#/instances/default')
  // `starts`: stopped when the address is saved, running (with the written
  // address) at the list's next read, as an instance started meanwhile.
  const bff = fakeBff({
    instances: [item(state === 'active' ? 'active' : 'inactive')],
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    interfaces: () =>
      reply(
        200,
        INTERFACES.filter((i) => i.loopback).concat({
          name: 'eno1',
          up: true,
          loopback: false,
          addresses: [{ ip: '192.168.50.210', scope: 'private' }],
        }),
      ),
    ...rest,
    ...(state === 'starts' && rest.instanceAddress !== undefined
      ? {
          instanceAddress: (
            ...args: Parameters<NonNullable<BffOptions['instanceAddress']>>
          ) => {
            bff.setInstances([item('active', 8581)])
            return (
              rest.instanceAddress as NonNullable<BffOptions['instanceAddress']>
            )(...args)
          },
        }
      : {}),
  })
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('button', { name: words('run-restart') })
  await quiet(bff)
  return { bff, main }
}

/** The head's button named `name` (Start, Stop or Restart). */
function head(main: HTMLElement, name: string): HTMLButtonElement {
  return within(main).getByRole('button', {
    name: words(name),
  }) as HTMLButtonElement
}

/** A section of the page by its heading. */
async function section(main: HTMLElement, key: string): Promise<HTMLElement> {
  const h2 = await within(main).findByRole('heading', {
    level: 2,
    name: words(key),
  })
  return (h2.closest('section') ?? h2.parentElement) as HTMLElement
}

/** The non-empty status lines of a section: a line that ended is empty. */
function lines(s: HTMLElement): string[] {
  return within(s)
    .queryAllByRole('status')
    .map((el) => text(el))
    .filter((t) => t !== '')
}

async function profileSection(main: HTMLElement): Promise<HTMLElement> {
  const s = await section(main, 'instance-profile-title')
  await within(s).findByRole('link', { name: 'Default profile' })
  return s
}

/** The switch of the Instance profile section to the Coder profile, pressed. */
async function switchToCoder(s: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  fireEvent.change(
    within(s).getByRole('combobox', {
      name: words('instance-profile-switch-label'),
    }),
    { target: { value: 'coder' } },
  )
  press(
    within(s).getByRole('button', { name: words('instance-profile-switch') }),
  )
  await waitFor(() =>
    expect(bff.calls.filter((c) => c.path === PROFILE_PUT)).toHaveLength(1),
  )
}

/** The instance started meanwhile: the next list read shows it running, so the
 *  head's Restart is switched on while a save, stopped at its click, is held. */
async function started(bff: ReturnType<typeof fakeBff>) {
  bff.setInstances([item('active', 8581)])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(6_000)
  })
}

/** The Port input of the Address section: the one text box of its group. */
function portInput(s: HTMLElement): HTMLElement {
  return within(
    within(s).getByRole('group', { name: words('instance-address-port') }),
  ).getByRole('textbox')
}

/** The Address section's choice and port, filled and saved: all interfaces
 *  (no public address on the fake's list), port 8581. */
async function saveAddress(s: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  fireEvent.click(
    await within(s).findByRole('radio', { name: words('bind-all') }),
  )
  type(portInput(s), '8581')
  press(within(s).getByRole('button', { name: words('instance-address-save') }))
  await waitFor(() =>
    expect(bff.calls.filter((c) => c.path === ADDRESS_PUT)).toHaveLength(1),
  )
}

// ── RO.13: the other lines are not touched ───────────────────────────────

test('56 RO.13: the Instance profile line without a restart (instance-profile-switched) stays after the head’s Restart', async () => {
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceProfileSwitch: () => reply(200, { running: [], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  const sentence = words('instance-profile-switched', 'Coder profile')
  await waitFor(() => expect(lines(s)).toEqual([sentence]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(within(main).getByText(words('run-restarting'))).toBeTruthy(),
  )
  expect(lines(s), 'the line stays').toEqual([sentence])
})

test('56 RO.13: the Notice rows of the Address section stay after the head’s Restart', async () => {
  const { bff, main } = await pageLoaded({
    state: 'starts',
    instanceAddress: () =>
      reply(200, {
        running: ['default'],
        notConverged: [{ instance: 'elsewhere', key: 'device', args: [] }],
      }),
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(within(s).queryAllByRole('alert')).toHaveLength(1))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(within(main).getByText(words('run-restarting'))).toBeTruthy(),
  )
  expect(within(s).queryAllByRole('alert'), 'the notice stands').toHaveLength(1)
})

// ── RO.14: a head action sent after the line appeared ends it ────────────

test('56 RO.14: a Restart sent after the Instance profile line appeared empties that line, the head saying run-restarting in the same render', async () => {
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceProfileSwitch: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SWITCHED_TO_CODER()]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  expect(lines(s), 'the line ended').toEqual([])
  expect(within(main).getByText(words('run-restarting'))).toBeTruthy()
})

test('56 RO.14: a Start sent after the Address line appeared empties that line', async () => {
  const { bff, main } = await pageLoaded({
    state: 'inactive',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  press(head(main, 'run-start'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/start')).toHaveLength(1),
  )
  expect(lines(s), 'the line ended').toEqual([])
})

test('56 RO.14: one Restart ends both lines when both show', async () => {
  const { bff, main } = await pageLoaded({
    state: 'starts',
    instanceProfileSwitch: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const address = await section(main, 'instance-address-title')
  await saveAddress(address, bff)
  const profile = await profileSection(main)
  await switchToCoder(profile, bff)
  await waitFor(() => expect(lines(profile)).toEqual([SWITCHED_TO_CODER()]))
  await waitFor(() => expect(lines(address)).toEqual([SAVED_ADDRESS()]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  expect(lines(profile), 'the profile line ended').toEqual([])
  expect(lines(address), 'the address line ended').toEqual([])
})

test('56 RO.14: a Restart sent and answered before the line appeared does not end the line that follows', async () => {
  // 66c BI.7: the line is the one of a save made while stopped, and a Restart
  // is pressable only while it runs, so no click can be in flight when the
  // save answers (the old "clicked before the line" case). Pinned instead: a
  // Restart answered before, then the instance read as stopped, then the save.
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  bff.setInstances([item('inactive')])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(26_000)
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  await quiet(bff)
  expect(lines(s), 'the earlier Restart does not end it').toEqual([
    SAVED_ADDRESS(),
  ])
})

// ── RO.15: a failure keeps the line; an undo does not bring an ended one back ─

test('56 RO.15: a head action answered 503 keeps the line beside the head’s alert', async () => {
  const { bff, main } = await pageLoaded({
    state: 'starts',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(503, { key: 'request-failed', args: [] }),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  await quiet(bff)
  expect(lines(s), 'the line stays').toEqual([SAVED_ADDRESS()])
  expect(
    within(main).queryAllByRole('alert').length,
    'the head’s alert shows',
  ).toBeGreaterThan(0)
})

test('56 RO.15: after the line ended, an edit of the address fields and an undo never bring it back', async () => {
  const { bff, main } = await pageLoaded({
    state: 'starts',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  await waitFor(() => expect(lines(s)).toEqual([]))
  const port = portInput(s)
  type(port, '8590')
  type(port, '8581')
  expect(lines(s), 'the ended line stays ended').toEqual([])
})

// ── RO.16: the focus stays on the head button; nothing announces the removal ─

test('56 RO.16: the focus stays on the head’s Restart and the line’s removal adds no alert: only the head’s run status is said', async () => {
  const { bff, main } = await pageLoaded({
    state: 'starts',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  const restart = head(main, 'run-restart')
  press(restart)
  await waitFor(() =>
    expect(within(main).getByText(words('run-restarting'))).toBeTruthy(),
  )
  expect(document.activeElement, 'the focus stays on the head’s Restart').toBe(
    restart,
  )
  expect(within(s).queryAllByRole('alert'), 'no alert in the section').toEqual(
    [],
  )
  expect(lines(s), 'the line is gone').toEqual([])
})

test('56 RO.14: a Stop sent after the Instance profile line appeared empties that line', async () => {
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceProfileSwitch: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SWITCHED_TO_CODER()]))
  press(head(main, 'run-stop'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/stop')).toHaveLength(1),
  )
  expect(lines(s), 'the line ended').toEqual([])
})

// ── RO.14 review: a head action in flight while the save is, in either order ──

test('56 RO.14 (review): a Restart sent while the address save is in flight, the save answering running after the Restart is sent, shows the line and the Restart does not end it', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const save = deferred()
  const run = deferred()
  const { bff, main } = await pageLoaded({
    state: 'inactive',
    instanceAddress: () => save.promise,
    run: () => run.promise,
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await started(bff)
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  save.resolve(reply(200, { running: ['default'], notConverged: [] }))
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  run.resolve(reply(204))
  await quiet(bff)
  expect(lines(s), 'the line is not ended by that Restart').toEqual([
    SAVED_ADDRESS(),
  ])
})

test('56 RO.14 (review): a Restart whose 2xx arrives before the address save answers, then the save answering running, shows the line', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const save = deferred()
  const { bff, main } = await pageLoaded({
    state: 'inactive',
    instanceAddress: () => save.promise,
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await started(bff)
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  await quiet(bff)
  save.resolve(reply(200, { running: ['default'], notConverged: [] }))
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  await quiet(bff)
  expect(lines(s), 'the line still shows').toEqual([SAVED_ADDRESS()])
})

test('56 RO.14 (review): a Restart sent while the profile switch is in flight, the switch answering running after the Restart is sent, shows the line and the Restart does not end it', async () => {
  const switched = deferred()
  const run = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceProfileSwitch: () => switched.promise,
    run: () => run.promise,
  })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  switched.resolve(reply(200, { running: ['default'], notConverged: [] }))
  await waitFor(() => expect(lines(s)).toEqual([SWITCHED_TO_CODER()]))
  run.resolve(reply(204))
  await quiet(bff)
  expect(lines(s), 'the line is not ended by that Restart').toEqual([
    SWITCHED_TO_CODER(),
  ])
})

test('56 RO.14 (review): a Restart whose 2xx arrives before the profile switch answers, then the switch answering running, shows the line', async () => {
  const switched = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceProfileSwitch: () => switched.promise,
    run: () => reply(204),
  })
  const s = await profileSection(main)
  await switchToCoder(s, bff)
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  await quiet(bff)
  switched.resolve(reply(200, { running: ['default'], notConverged: [] }))
  await waitFor(() => expect(lines(s)).toEqual([SWITCHED_TO_CODER()]))
  await quiet(bff)
  expect(lines(s), 'the line still shows').toEqual([SWITCHED_TO_CODER()])
})

test('56 RO.14 (review S1): the page polls nothing while a head Restart is in flight, so the stopped path cannot be reached: the address save still sees it running and asks first', async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true })
  const run = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => run.promise,
  })
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  const reads = () =>
    bff.calls.filter((c) => c.method === 'GET' && c.path === '/api/instances')
      .length
  const before = reads()
  bff.setInstances([item('inactive')])
  await act(async () => {
    await vi.advanceTimersByTimeAsync(12_000)
  })
  expect(reads(), 'no list read while the Restart is in flight').toBe(before)
  const s = await section(main, 'instance-address-title')
  fireEvent.click(
    await within(s).findByRole('radio', { name: words('bind-all') }),
  )
  type(portInput(s), '8581')
  press(within(s).getByRole('button', { name: words('instance-address-save') }))
  await within(s).findByText(
    words('instance-bind-restart-question', 'llama.cpp :8100'),
  )
  expect(
    bff.calls.filter((c) => c.path === ADDRESS_PUT),
    'nothing written before the ask is answered',
  ).toHaveLength(0)
})
