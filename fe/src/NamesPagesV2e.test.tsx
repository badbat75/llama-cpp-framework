// Brief 28, slice V2e (create forms by name), the server and instance profile
// forms: the Name box is words, the hints read as the brief has them, a name is
// sent and no id, a 201 goes to the id it answers, the name refusals mark Name,
// and a create whose answer is unknown says so. Fixture ids are 8 hex digits and
// every name differs from its id. Test names cite the criterion first.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  en,
  fakeBff,
  held,
  quiet,
  reply,
  serverProfileDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

const SERVER_LIST = '/api/profiles/server'
const INSTANCE_LIST = '/api/profiles/instance'
const SERVER_ID = 'a1b2c3d4'
const OTHER_SERVER_ID = '5e6f7a8b'
const SERVER_NAME = 'Edge rig'
const OTHER_SERVER_NAME = 'Garage box'

const SERVERS: ServerProfile[] = [
  {
    id: SERVER_ID,
    name: SERVER_NAME,
    engine: 'llama.cpp',
    port: 8580,
    tags: [],
    instance: null,
  },
  {
    id: OTHER_SERVER_ID,
    name: OTHER_SERVER_NAME,
    engine: 'llama.cpp',
    port: 8581,
    tags: [],
    instance: null,
  },
]

const NAMES: ProfileNamesBody = {
  server: {
    [SERVER_ID]: SERVER_NAME,
    [OTHER_SERVER_ID]: OTHER_SERVER_NAME,
  },
  instance: {},
  model: {},
}

const KIND = {
  server: {
    list: SERVER_LIST,
    page: '#/profiles/server',
    opener: 'server-profiles-new',
    title: 'server-profiles-new-title',
    name: 'server-profile-name',
    create: 'serverProfileCreate' as const,
    hash: (id: string) => `#/profiles/server/${id}`,
  },
  instance: {
    list: INSTANCE_LIST,
    page: '#/profiles/instance',
    opener: 'instance-profiles-new',
    title: 'instance-profiles-new-title',
    name: 'instance-profile-name',
    create: 'instanceProfileCreate' as const,
    hash: (id: string) => `#/profiles/instance/${id}`,
  },
}

let dialogs: ReturnType<typeof stubDialog>

beforeEach(() => {
  dialogs = stubDialog()
})

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  dialogs.restore()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app at `hash`, with the fake bff; returns the bff and main. */
function open(hash: string, options: BffOptions = {}) {
  startAt(hash)
  const bff = fakeBff(options)
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** The page with its list read answered: the opener is shown only then (17b2.1). */
async function loaded(kind: keyof typeof KIND, options: BffOptions = {}) {
  const r = open(KIND[kind].page, options)
  await waitFor(() =>
    within(r.main).getByRole('button', { name: en(KIND[kind].opener) }),
  )
  return r
}

function press(el: HTMLElement) {
  el.focus()
  fireEvent.click(el)
}

function type(input: HTMLElement, value: string) {
  fireEvent.change(input, { target: { value } })
}

async function openForm(main: HTMLElement, kind: keyof typeof KIND) {
  press(within(main).getByRole('button', { name: en(KIND[kind].opener) }))
  return within(main).findByRole('form', { name: en(KIND[kind].title) })
}

function boxIn(form: HTMLElement, label: string): HTMLInputElement {
  return within(form).getByRole('textbox', { name: label }) as HTMLInputElement
}

function buttonIn(form: HTMLElement, key: string): HTMLElement {
  return within(form).getByRole('button', { name: en(key) })
}

function described(el: HTMLElement): string[] {
  return (el.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter((id) => id !== '')
    .map((id) => document.getElementById(id)?.textContent ?? '')
}

function creates(bff: ReturnType<typeof fakeBff>, kind: keyof typeof KIND) {
  return bff.to('POST', KIND[kind].list)
}

function listReads(bff: ReturnType<typeof fakeBff>, kind: keyof typeof KIND) {
  return bff.to('GET', KIND[kind].list)
}

/** The strings file, read as text (the brief's wording is pinned literally). */
const table: Record<string, string> = JSON.parse(
  readFileSync(join(import.meta.dirname, 'strings', 'en_US.json'), 'utf8'),
)

// ── Server profiles (28 V2e.1 to V2e.4) ─────────────────────────────────

test('28 V2e.1: the server Name is words, so its box has no mono class and no autocapitalize off', async () => {
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
  })
  const form = await openForm(main, 'server')
  const box = boxIn(form, en(KIND.server.name))
  expect(box.classList.contains('mono'), 'no mono class').toBe(false)
  expect(box.getAttribute('autocapitalize'), 'not autocapitalize off').not.toBe(
    'off',
  )
})

test('28 V2e.1: the server Name hint reads 1 to 64 characters, without ; or #.', () => {
  expect(table['server-profile-name-hint']).toBe(
    '1 to 64 characters, without ; or #.',
  )
})

test('28 V2e.2: the copy source lists each server profile by its name, its id the value', async () => {
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
  })
  const form = await openForm(main, 'server')
  press(within(form).getByRole('radio', { name: en('server-source-copy') }))
  const select = within(form).getByRole('combobox', {
    name: en('server-profile-copy-from'),
  }) as HTMLSelectElement
  const option = [...select.querySelectorAll('option')].find(
    (o) => o.value === OTHER_SERVER_ID,
  )
  expect(option?.textContent, 'the option text is the name').toBe(
    OTHER_SERVER_NAME,
  )
})

test('28 V2e.2: a name the list already has (letter case aside) is sent to the manager, not refused here', async () => {
  const { bff, main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
  })
  const form = await openForm(main, 'server')
  type(boxIn(form, en(KIND.server.name)), 'edge RIG')
  press(buttonIn(form, 'create-button'))
  await waitFor(() => expect(creates(bff, 'server')).toHaveLength(1))
  expect(creates(bff, 'server')[0]!.body, 'the name is sent, no id').toEqual({
    engine: 'llama.cpp',
    name: 'edge RIG',
  })
  expect(
    within(form).queryByText(en('api-profile-name-taken', 'edge RIG')),
    'no client refusal',
  ).toBeNull()
})

test('28 V2e.3: a 201 goes to the id the reply names, not to the typed name', async () => {
  const { bff, main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () => reply(201, { id: 'edge-box-1' }),
  })
  const form = await openForm(main, 'server')
  type(boxIn(form, en(KIND.server.name)), 'Edge Box')
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.server.hash('edge-box-1')),
  )
  expect(creates(bff, 'server'), 'one create').toHaveLength(1)
})

test('28 V2e.3: a 201 with no id says create-unknown and reads the list again', async () => {
  const { bff, main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () => reply(201, {}),
  })
  const form = await openForm(main, 'server')
  const reads = listReads(bff, 'server').length
  type(boxIn(form, en(KIND.server.name)), 'edge-box')
  press(buttonIn(form, 'create-button'))
  await within(form).findByText(en('create-unknown'))
  await waitFor(() =>
    expect(
      listReads(bff, 'server').length,
      'the list is read again',
    ).toBeGreaterThan(reads),
  )
})

test('28 V2e.3: a 503 says create-unknown and reads the list again', async () => {
  const { bff, main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  const form = await openForm(main, 'server')
  const reads = listReads(bff, 'server').length
  type(boxIn(form, en(KIND.server.name)), 'edge-box')
  press(buttonIn(form, 'create-button'))
  await within(form).findByText(en('create-unknown'))
  await waitFor(() =>
    expect(
      listReads(bff, 'server').length,
      'the list is read again',
    ).toBeGreaterThan(reads),
  )
})

test('28 V2e.4: a profile-bad-name refusal with no field puts api-profile-bad-name under Name, marks it and focuses it', async () => {
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () =>
      reply(422, { key: 'profile-bad-name', args: [] }),
  })
  const form = await openForm(main, 'server')
  const name = boxIn(form, en(KIND.server.name))
  type(name, 'edge\tbox')
  press(buttonIn(form, 'create-button'))
  const text = en('api-profile-bad-name')
  const error = await within(form).findByText(text)
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
  expect(described(name), 'Name is described by it').toContain(text)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(name),
  )
  expect(within(form).queryAllByRole('alert'), 'not the alert').toHaveLength(0)
})

test('28 V2e.4: a profile-name-taken refusal puts api-profile-name-taken with the name under Name and marks it', async () => {
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () =>
      reply(409, { key: 'profile-name-taken', args: ['Edge rig'] }),
  })
  const form = await openForm(main, 'server')
  const name = boxIn(form, en(KIND.server.name))
  type(name, 'Edge rig')
  press(buttonIn(form, 'create-button'))
  const text = en('api-profile-name-taken', 'Edge rig')
  const error = await within(form).findByText(text)
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
  expect(described(name), 'Name is described by it').toContain(text)
})

// ── Instance profiles (28 V2e.1 to V2e.4) ───────────────────────────────

test('28 V2e.1: the instance Name is words, so its box has no mono class and no autocapitalize off', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
  })
  const form = await openForm(main, 'instance')
  const box = boxIn(form, en(KIND.instance.name))
  expect(box.classList.contains('mono'), 'no mono class').toBe(false)
  expect(box.getAttribute('autocapitalize'), 'not autocapitalize off').not.toBe(
    'off',
  )
})

test('28 V2e.1: the instance Name hint reads 1 to 64 characters, without ; or #.', () => {
  expect(table['instance-profile-name-hint']).toBe(
    '1 to 64 characters, without ; or #.',
  )
})

test('28 V2e.3: a 201 of an instance profile goes to the id the reply names, not to the typed name', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () => reply(201, { id: '7f6e5d4c' }),
  })
  const form = await openForm(main, 'instance')
  type(boxIn(form, en(KIND.instance.name)), 'Night profile')
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.instance.hash('7f6e5d4c')),
  )
})

test('28 V2e.3: a 503 of an instance profile create says create-unknown and reads the list again', async () => {
  const { bff, main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () =>
      reply(503, { key: 'client-unavailable', args: [] }),
  })
  const form = await openForm(main, 'instance')
  const reads = listReads(bff, 'instance').length
  type(boxIn(form, en(KIND.instance.name)), 'night')
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
  press(buttonIn(form, 'create-button'))
  await within(form).findByText(en('create-unknown'))
  await waitFor(() =>
    expect(
      listReads(bff, 'instance').length,
      'the list is read again',
    ).toBeGreaterThan(reads),
  )
})

test('28 V2e.4: an instance profile-bad-name refusal puts api-profile-bad-name under Name and marks it', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () =>
      reply(422, { key: 'profile-bad-name', args: [] }),
  })
  const form = await openForm(main, 'instance')
  const name = boxIn(form, en(KIND.instance.name))
  type(name, 'x')
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
  press(buttonIn(form, 'create-button'))
  const error = await within(form).findByText(en('api-profile-bad-name'))
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
})

test('28 V2e.4: an instance profile-name-taken refusal puts api-profile-name-taken under Name and marks it', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () =>
      reply(409, { key: 'profile-name-taken', args: ['Night profile'] }),
  })
  const form = await openForm(main, 'instance')
  const name = boxIn(form, en(KIND.instance.name))
  type(name, 'Night profile')
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
  press(buttonIn(form, 'create-button'))
  const error = await within(form).findByText(
    en('api-profile-name-taken', 'Night profile'),
  )
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
})

// ── The names are read before the page moves (28 V2e.3) ─────────────────

/** The names read after a create: `gate.names` while the gate is off; held
 * until `hold.resolve` while `gate.on`; refused 503 when `gate.on` and `gate.fail`. */
function namesGate() {
  const gate = { on: false, fail: false, names: NAMES }
  const hold = held()
  const profileNames = (init?: RequestInit) => {
    if (!gate.on) return reply(200, gate.names)
    if (gate.fail) return reply(503, { key: 'client-unavailable', args: [] })
    return hold.answer(init)
  }
  return { gate, hold, profileNames }
}

/** Every moment the page shows Name not read, from now until `stop()`. */
function watchUnread() {
  let hits = 0
  const observer = new MutationObserver(() => {
    if ((document.body.textContent ?? '').includes(en('name-unread'))) hits += 1
  })
  observer.observe(document.body, {
    childList: true,
    subtree: true,
    characterData: true,
  })
  return { hits: () => hits, stop: () => observer.disconnect() }
}

/** The names with one more profile of `pool` named `name`. */
function named(
  pool: keyof ProfileNamesBody,
  id: string,
  name: string,
): ProfileNamesBody {
  return { ...NAMES, [pool]: { ...NAMES[pool], [id]: name } }
}

/** The instance form's server, picked by its id. */
function pickServer(form: HTMLElement) {
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
}

test('28 V2e.3: with the names read held after the server 201, the page does not move yet', async () => {
  const names = namesGate()
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    serverProfileCreate: () => reply(201, { id: 'edge-box-1' }),
  })
  const form = await openForm(main, 'server')
  type(boxIn(form, en(KIND.server.name)), 'Edge Box')
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  expect(window.location.hash, 'the page has not moved').toBe(KIND.server.page)
})

test('28 V2e.3: released, the server page goes to the new id and never shows Name not read', async () => {
  const names = namesGate()
  const { bff, main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    serverProfileCreate: () => reply(201, { id: 'edge-box-1' }),
    serverProfile: () =>
      reply(200, serverProfileDoc({}, { instance: null, usedBy: [] })),
  })
  const form = await openForm(main, 'server')
  type(boxIn(form, en(KIND.server.name)), 'Edge Box')
  const unread = watchUnread()
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  names.gate.on = false
  names.gate.names = named('server', 'edge-box-1', 'Edge Box')
  names.hold.resolve(reply(200, names.gate.names))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.server.hash('edge-box-1')),
  )
  await quiet(bff)
  unread.stop()
  expect(unread.hits(), 'Name not read was never on screen').toBe(0)
})

test('28 V2e.3: a failed server names read (503) still goes to the new id, the profile was created', async () => {
  const names = namesGate()
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    serverProfileCreate: () => reply(201, { id: 'edge-box-1' }),
  })
  const form = await openForm(main, 'server')
  type(boxIn(form, en(KIND.server.name)), 'Edge Box')
  names.gate.on = true
  names.gate.fail = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.server.hash('edge-box-1')),
  )
})

test('28 V2e.3: with the names read held after the instance 201, the page does not move yet', async () => {
  const names = namesGate()
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    instanceProfiles: [],
    instanceProfileCreate: () => reply(201, { id: '7f6e5d4c' }),
  })
  const form = await openForm(main, 'instance')
  type(boxIn(form, en(KIND.instance.name)), 'Night profile')
  pickServer(form)
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  expect(window.location.hash, 'the page has not moved').toBe(
    KIND.instance.page,
  )
})

test('28 V2e.3: released, the instance page goes to the new id and never shows Name not read', async () => {
  const names = namesGate()
  const { bff, main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    instanceProfiles: [],
    instanceProfileCreate: () => reply(201, { id: '7f6e5d4c' }),
  })
  const form = await openForm(main, 'instance')
  type(boxIn(form, en(KIND.instance.name)), 'Night profile')
  pickServer(form)
  const unread = watchUnread()
  names.gate.on = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(names.hold.signals.length, 'the names are read').toBeGreaterThan(0),
  )
  names.gate.on = false
  names.gate.names = named('instance', '7f6e5d4c', 'Night profile')
  names.hold.resolve(reply(200, names.gate.names))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.instance.hash('7f6e5d4c')),
  )
  await quiet(bff)
  unread.stop()
  expect(unread.hits(), 'Name not read was never on screen').toBe(0)
})

test('28 V2e.3: a failed instance names read (503) still goes to the new id, the profile was created', async () => {
  const names = namesGate()
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: names.profileNames,
    instanceProfiles: [],
    instanceProfileCreate: () => reply(201, { id: '7f6e5d4c' }),
  })
  const form = await openForm(main, 'instance')
  type(boxIn(form, en(KIND.instance.name)), 'Night profile')
  pickServer(form)
  names.gate.on = true
  names.gate.fail = true
  press(buttonIn(form, 'create-button'))
  await waitFor(() =>
    expect(window.location.hash).toBe(KIND.instance.hash('7f6e5d4c')),
  )
})

// ── Designer round for V2e: the refusals that name Name or Server (B1, B2) ──

test('28 V2e.4 (designer B1): a server comment-markers refusal marks Name, puts its text under Name, focuses it, and no form alert', async () => {
  const { main } = await loaded('server', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    serverProfileCreate: () =>
      reply(422, { key: 'comment-markers', args: ['Name'], field: 'Name' }),
  })
  const form = await openForm(main, 'server')
  const name = boxIn(form, en(KIND.server.name))
  type(name, 'edge;box')
  press(buttonIn(form, 'create-button'))
  const text = en('api-comment-markers', 'Name')
  const error = await within(form).findByText(text)
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
  expect(described(name), 'Name is described by it').toContain(text)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(name),
  )
  expect(within(form).queryAllByRole('alert'), 'not the alert').toHaveLength(0)
})

test('28 V2e.4 (designer B1): an instance comment-markers refusal with no field marks Name, puts its text under Name, focuses it, and no form alert', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () =>
      reply(422, { key: 'comment-markers', args: ['Name'] }),
  })
  const form = await openForm(main, 'instance')
  const name = boxIn(form, en(KIND.instance.name))
  type(name, 'night;rig')
  fireEvent.change(
    within(form).getByRole('combobox', {
      name: en('instance-profiles-column-server'),
    }),
    { target: { value: SERVER_ID } },
  )
  press(buttonIn(form, 'create-button'))
  const text = en('api-comment-markers', 'Name')
  const error = await within(form).findByText(text)
  expect(before(name, error), 'the text is under Name').toBe(true)
  expect(name.getAttribute('aria-invalid'), 'Name is marked').toBe('true')
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on Name').toBe(name),
  )
  expect(within(form).queryAllByRole('alert'), 'not the alert').toHaveLength(0)
})

test('28 V2e.4 (designer B2): an instance no-server-profile-named refusal puts its text under Server profile, marks the select and focuses it', async () => {
  const { main } = await loaded('instance', {
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfiles: [],
    instanceProfileCreate: () =>
      reply(422, {
        key: 'no-server-profile-named',
        args: [SERVER_ID],
        field: 'server',
      }),
  })
  const form = await openForm(main, 'instance')
  type(boxIn(form, en(KIND.instance.name)), 'night')
  const select = within(form).getByRole('combobox', {
    name: en('instance-profiles-column-server'),
  }) as HTMLSelectElement
  fireEvent.change(select, { target: { value: SERVER_ID } })
  press(buttonIn(form, 'create-button'))
  const text = en('api-no-server-profile-named')
  const error = await within(form).findByText(text)
  expect(before(select, error), 'the text is under Server profile').toBe(true)
  expect(select.getAttribute('aria-invalid'), 'the select is marked').toBe(
    'true',
  )
  expect(described(select), 'the select is described by it').toContain(text)
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the select').toBe(select),
  )
})

test('28 V2e (designer 4): the strings of the model list and copy read the designer wording in en_US', () => {
  expect(table['model-profiles-new-note']).toBe(
    'A new model profile is listed by no instance profile until you add it to one.',
  )
  expect(table['model-profile-copy-hint']).toBe(
    'Every setting of that profile is copied, comments included. No instance profile lists the copy until you add it to one.',
  )
})
