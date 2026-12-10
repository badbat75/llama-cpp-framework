// Brief 56, section 2b (fe/briefs/56-restart-offer-clears.md): the instance
// page's two "restart it to apply" lines, `instance-profile-switched-restart`
// (the Instance profile section) and `instance-address-saved-restart` (the
// Address section), end once a Start, Stop or Restart of the page's head is
// sent (2xx). RO.13 to RO.16. The page's other lines and its Notice rows stay.
// Beside InstanceProfiles5.test.tsx, which pins the two lines as they are
// written today.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test } from 'vitest'
import App from './App.tsx'
import strings from './strings/en_US.json'
import {
  deferred,
  fakeBff,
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
 *  inactive one, Start for an active one (run.ts `inactiveIn`). */
function item(state: 'active' | 'inactive'): Instance {
  return {
    id: 'default',
    engine: 'llama.cpp',
    state,
    port: 8100,
    serverProfile: 'default',
    instanceProfile: 'default',
    hostname: '127.0.0.1',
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
  words('instance-address-saved-restart', '10.0.0.9', '8581')

afterEach(() => {
  cleanup()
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
  options: BffOptions & { state: 'active' | 'inactive' },
) {
  const { state, ...rest } = options
  startAt('#/instances/default')
  const bff = fakeBff({
    instances: [item(state)],
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    ...rest,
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

/** The Address section's fields, filled and saved to 10.0.0.9:8581. */
async function saveAddress(s: HTMLElement, bff: ReturnType<typeof fakeBff>) {
  type(
    within(s).getByLabelText(words('instance-address-host'), {
      selector: 'input',
    }),
    '10.0.0.9',
  )
  type(
    within(s).getByLabelText(words('instance-address-port'), {
      selector: 'input',
    }),
    '8581',
  )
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
    state: 'active',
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
    state: 'active',
    instanceProfileSwitch: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => reply(204),
  })
  const profile = await profileSection(main)
  await switchToCoder(profile, bff)
  const address = await section(main, 'instance-address-title')
  await saveAddress(address, bff)
  await waitFor(() => expect(lines(profile)).toEqual([SWITCHED_TO_CODER()]))
  await waitFor(() => expect(lines(address)).toEqual([SAVED_ADDRESS()]))
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  expect(lines(profile), 'the profile line ended').toEqual([])
  expect(lines(address), 'the address line ended').toEqual([])
})

test('56 RO.14: a Restart clicked before the line appeared, still in flight when the save answers, does not end the line once it is sent', async () => {
  const gate = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceAddress: () =>
      reply(200, { running: ['default'], notConverged: [] }),
    run: () => gate.promise,
  })
  press(head(main, 'run-restart'))
  await waitFor(() =>
    expect(bff.to('POST', '/api/instances/default/restart')).toHaveLength(1),
  )
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
  await waitFor(() => expect(lines(s)).toEqual([SAVED_ADDRESS()]))
  gate.resolve(reply(204))
  await quiet(bff)
  expect(lines(s), 'the click before the line does not end it').toEqual([
    SAVED_ADDRESS(),
  ])
})

// ── RO.15: a failure keeps the line; an undo does not bring an ended one back ─

test('56 RO.15: a head action answered 503 keeps the line beside the head’s alert', async () => {
  const { bff, main } = await pageLoaded({
    state: 'active',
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
    state: 'active',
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
  const host = within(s).getByLabelText(words('instance-address-host'), {
    selector: 'input',
  })
  type(host, '10.0.0.7')
  type(host, '10.0.0.9')
  expect(lines(s), 'the ended line stays ended').toEqual([])
})

// ── RO.16: the focus stays on the head button; nothing announces the removal ─

test('56 RO.16: the focus stays on the head’s Restart and the line’s removal adds no alert: only the head’s run status is said', async () => {
  const { bff, main } = await pageLoaded({
    state: 'active',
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
  const save = deferred()
  const run = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceAddress: () => save.promise,
    run: () => run.promise,
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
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
  const save = deferred()
  const { bff, main } = await pageLoaded({
    state: 'active',
    instanceAddress: () => save.promise,
    run: () => reply(204),
  })
  const s = await section(main, 'instance-address-title')
  await saveAddress(s, bff)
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
