// Brief 28, slice V2a (fe/briefs/28-names.md, section 3): the names store and the
// three lists. The whole app renders against the fake bff (mocked fetch), which
// answers GET /api/profiles/names (28 V1e: `{server, instance, model}`, each
// `{id: name}`) from the pools the test names. Every fixture id is 8 hex digits
// and every name differs from its id, so a page that shows an id is caught.
// Test names cite the criterion first, `28 V2a.n`.
import {
  cleanup,
  fireEvent,
  render,
  screen,
  waitFor,
  within,
} from '@testing-library/react'
import { afterEach, expect, test, vi } from 'vitest'
import App from './App.tsx'
import {
  deferred,
  en,
  fakeBff,
  isHidden,
  navigate,
  quiet,
  reply,
  startAt,
  type BffOptions,
  type ModelProfile,
  type ProfileNamesBody,
  type InstanceProfile,
  type ServerProfile,
} from './test/bff.ts'
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
import { instanceProfileHref, serverProfileHref } from './route.ts'

const SERVER_ID = 'a1b2c3d4'
const GARAGE_ID = '0badf00d'
const INSTANCE_ID = 'f0e1d2c3'
const QWEN_ID = 'a9b8c7d6'
const GEMMA_ID = 'c3d4e5f6'
const LONG_NAME = 'Ab'.repeat(32)

const SERVERS: ServerProfile[] = [
  {
    id: SERVER_ID,
    name: 'Edge rig',
    tags: [],
    engine: 'llama.cpp',
    port: 8580,
    instance: null,
    usedBy: [INSTANCE_ID],
  },
  {
    id: GARAGE_ID,
    name: 'Garage box',
    tags: [],
    engine: 'llama.cpp',
    port: 8581,
    instance: null,
    usedBy: [],
  },
]

const INSTANCE_PROFILES: InstanceProfile[] = [
  {
    id: INSTANCE_ID,
    name: 'Night rig',
    server: SERVER_ID,
    models: [QWEN_ID],
    usedBy: [],
  },
]

// The file order puts Qwen first: by name Gemma sorts first, by id Qwen does.
const MODELS: ModelProfile[] = [
  {
    id: QWEN_ID,
    name: 'Qwen chat',
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    usedBy: [INSTANCE_ID],
    model: '',
  },
  {
    id: GEMMA_ID,
    name: 'Gemma garden',
    engine: 'llama.cpp',
    engineAvailable: true,
    engines: [{ id: 'llama.cpp', available: true }],
    usedBy: [],
    model: '',
  },
]

const NAMES: ProfileNamesBody = {
  server: { [SERVER_ID]: 'Edge rig', [GARAGE_ID]: 'Garage box' },
  instance: { [INSTANCE_ID]: 'Night rig' },
  model: { [QWEN_ID]: 'Qwen chat', [GEMMA_ID]: 'Gemma garden' },
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The app at a hash, its pools as the fixtures above unless the test says. */
function open(hash: string, options: BffOptions = {}) {
  startAt(hash)
  const bff = fakeBff({
    serverProfiles: SERVERS,
    instanceProfiles: INSTANCE_PROFILES,
    modelProfiles: MODELS,
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

const namesReads = (bff: ReturnType<typeof fakeBff>) =>
  bff.to('GET', '/api/profiles/names')

/**
 * The shown data rows of a table: the rows whose engine column reads llama.cpp
 * and that are not hidden (a filter hides the rows it lets no through).
 */
function dataRows(t: HTMLElement): HTMLElement[] {
  return within(t)
    .getAllByRole('row')
    .filter(
      (row) => (row.textContent ?? '').includes('llama.cpp') && !isHidden(row),
    )
}

// ── Failure paths first ─────────────────────────────────────────────────

test('28 V2a.4: a row whose name is null shows "Name not read", never its id; its minus is aria-disabled and names-failed says so once, as a polite status', async () => {
  const { main } = open('#/profiles/server', {
    serverProfiles: [
      SERVERS[0]!,
      { id: GARAGE_ID, name: null, tags: [], usedBy: [] },
    ],
  })
  const cell = await within(main).findByText(en('name-unread'))
  const row = cell.closest('tr')!
  expect(row.textContent, 'the row shows no id').not.toContain(GARAGE_ID)
  expect(
    within(row).getByRole('button').getAttribute('aria-disabled'),
    'the minus of an unread row is aria-disabled',
  ).toBe('true')
  // Showing text only: a visually hidden description is not a second showing.
  const failed = within(main)
    .getAllByText(en('names-failed'))
    .filter((el) => !el.closest('.visually-hidden'))
  expect(failed, 'names-failed shows once above the table').toHaveLength(1)
  expect(
    failed[0]!.closest('[role="status"]'),
    'a polite status, not an alert',
  ).not.toBeNull()
  expect(
    within(main)
      .queryAllByRole('alert')
      .some((a) => a.textContent?.includes(en('names-failed'))),
    'no alert holds names-failed',
  ).toBe(false)
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
    'Read again is offered',
  ).toBeTruthy()
})

test('28 V2a.4: Read again reads the names once more and keeps the focus on itself while a name is still unread', async () => {
  const { bff, main } = open('#/profiles/server', {
    serverProfiles: [{ id: GARAGE_ID, name: null, tags: [], usedBy: [] }],
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(namesReads(bff)).toHaveLength(2))
  await waitFor(() =>
    expect(document.activeElement, 'the focus stays on Read again').toBe(
      within(main).getByRole('button', { name: en('read-again') }),
    ),
  )
})

test('28 V2a.4: a reference the names do not hold, after a read that worked, shows "Name not read" and not the instance profile id', async () => {
  const names: ProfileNamesBody = {
    server: NAMES.server,
    instance: {},
    model: NAMES.model,
  }
  const { main } = open('#/profiles/server', {
    profileNames: names,
    instanceProfiles: INSTANCE_PROFILES,
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  expect(
    within(main).getByText(en('name-unread')),
    'the Used by reference reads Name not read',
  ).toBeTruthy()
  expect(
    main.textContent,
    'the id of the reference is not shown',
  ).not.toContain(INSTANCE_ID)
})

test('28 V2a.1: a names read that fails keeps the last names, and nobody is signed out', async () => {
  let reads = 0
  const { bff, main } = open('#/profiles/server', {
    profileNames: () => {
      reads += 1
      return reads === 1
        ? reply(200, NAMES)
        : reply(503, { key: 'client-unavailable', args: [] })
    },
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  navigate('#/profiles/model')
  await within(screen.getByRole('main')).findByRole('table', {
    name: en('model-profiles-title'),
  })
  navigate('#/profiles/server')
  const again = await within(screen.getByRole('main')).findByRole('link', {
    name: 'Edge rig',
  })
  expect(again, 'the last names are kept').toBeTruthy()
  expect(
    document.querySelector('.signin-page'),
    'the failed names read does not sign out',
  ).toBeNull()
  expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThanOrEqual(2)
})

test('28 V2a.3: while the first names read is pending the list shows no table, no id and no unread name', async () => {
  const gate = deferred()
  const { bff, main } = open('#/profiles/server', {
    profileNames: () => gate.promise,
  })
  await waitFor(() =>
    expect(
      bff.to('GET', '/api/profiles/server'),
      'the pool answered',
    ).toHaveLength(1),
  )
  expect(within(main).queryByRole('table'), 'no table yet').toBeNull()
  expect(main.textContent, 'no id').not.toContain(SERVER_ID)
  expect(main.textContent, 'no Name not read flash').not.toContain(
    en('name-unread'),
  )
  gate.resolve(reply(200, NAMES))
  await within(main).findByRole('link', { name: 'Edge rig' })
})

// ── 28 V2a.1: when the store reads ─────────────────────────────────────

test('28 V2a.1: the names are read once at sign-in', async () => {
  const { bff, main } = open('#/profiles/server')
  await waitFor(() => expect(namesReads(bff)).toHaveLength(1))
  await within(main).findByRole('link', { name: 'Edge rig' })
  expect(namesReads(bff), 'one read, not one per row').toHaveLength(1)
})

test('28 V2a.1: a page change reads the names again', async () => {
  const { bff } = open('#/profiles/server')
  await waitFor(() => expect(namesReads(bff)).toHaveLength(1))
  navigate('#/profiles/model')
  await waitFor(() => expect(namesReads(bff)).toHaveLength(2))
})

test('28 V2a.1: a delete reads the names again', async () => {
  const { bff, main } = open('#/profiles/server')
  const row = (
    await within(main).findByRole('link', { name: 'Garage box' })
  ).closest('tr')!
  fireEvent.click(within(row).getByRole('button'))
  fireEvent.click(
    await within(main).findByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() =>
    expect(bff.to('DELETE', `/api/profiles/server/${GARAGE_ID}`)).toHaveLength(
      1,
    ),
  )
  await waitFor(() => expect(namesReads(bff)).toHaveLength(2))
})

test('28 V2a.1: a create reads the names again, before the page moves to the new profile', async () => {
  const reads: string[] = []
  const { bff, main } = open('#/profiles/server', {
    profileNames: () => {
      reads.push(window.location.hash)
      return reply(200, NAMES)
    },
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  fireEvent.click(
    within(main).getByRole('button', { name: en('server-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('server-profiles-new-title'),
  })
  fireEvent.change(within(form).getAllByRole('textbox')[0]!, {
    target: { value: NEW_ID },
  })
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await waitFor(() =>
    expect(bff.to('POST', '/api/profiles/server')).toHaveLength(1),
  )
  await waitFor(() => expect(reads).toHaveLength(3))
  expect(reads, 'the open, the create, then the new page').toEqual([
    '#/profiles/server',
    '#/profiles/server',
    `#/profiles/server/${NEW_ID}`,
  ])
})

// ── 28 V2a.2: link text is the name, href the id ──────────────────────

test('28 V2a.2: a server profile row links its name, and its href holds the id', async () => {
  const { main } = open('#/profiles/server')
  const link = await within(main).findByRole('link', { name: 'Edge rig' })
  expect(link.getAttribute('href')).toBe(serverProfileHref(SERVER_ID))
})

test('28 V2a.2: a Used by reference on the server list links the instance profile by its name', async () => {
  const { main } = open('#/profiles/server')
  const link = await within(main).findByRole('link', { name: 'Night rig' })
  expect(link.getAttribute('href')).toBe(instanceProfileHref(INSTANCE_ID))
})

test('28 V2a.2: the instance profiles list names its row and its Server reference', async () => {
  const { main } = open('#/profiles/instance')
  // Two links name the server profile by design (the Server column and the row's
  // muted line, 26.2): each one reaches its page.
  const servers = await within(main).findAllByRole('link', { name: 'Edge rig' })
  for (const server of servers)
    expect(server.getAttribute('href')).toBe(serverProfileHref(SERVER_ID))
  const row = within(main).getByRole('link', { name: 'Night rig' })
  expect(row.getAttribute('href')).toBe(instanceProfileHref(INSTANCE_ID))
})

test('28 V2a.2: the model list shows its Used by reference by the instance profile name', async () => {
  const { main } = open('#/profiles/model')
  const t = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  // The file order: the first row is the Qwen profile, the one a profile uses.
  const qwen = dataRows(t)[0]!
  expect(qwen.textContent, 'the Used by reads the name').toContain('Night rig')
  expect(qwen.textContent, 'and not the id').not.toContain(INSTANCE_ID)
})

// ── 28 V2a.5: the minus, its question and its status carry the name ───

test('28 V2a.5: the minus of a row is named by the profile name, not its id', async () => {
  const { main } = open('#/profiles/server')
  const row = (
    await within(main).findByRole('link', { name: 'Edge rig' })
  ).closest('tr')!
  expect(
    within(row).getByRole('button', {
      name: en('server-profiles-delete-row', 'Edge rig'),
    }),
  ).toBeTruthy()
})

test('28 V2a.5: the delete question and the deleted status say the name', async () => {
  const { main } = open('#/profiles/server')
  const row = (
    await within(main).findByRole('link', { name: 'Garage box' })
  ).closest('tr')!
  fireEvent.click(within(row).getByRole('button'))
  const question = en('server-profiles-delete-question', 'Garage box')
  expect(
    await within(main).findByText(question),
    'the question names the profile',
  ).toBeTruthy()
  fireEvent.click(
    within(main).getByRole('button', { name: en('confirm-delete') }),
  )
  expect(
    await within(main).findByText(en('server-profiles-deleted', 'Garage box')),
    'the status names the profile',
  ).toBeTruthy()
})

// ── 28 V2a.6: the model list filters and sorts on names ───────────────

test('28 V2a.6: the model filter matches a profile by its name', async () => {
  const { main } = open('#/profiles/model')
  const t = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  fireEvent.change(
    within(main).getByRole('searchbox', {
      name: en('model-profiles-filter-label'),
    }),
    { target: { value: 'Qwen' } },
  )
  await waitFor(() => expect(dataRows(t), 'only the Qwen row').toHaveLength(1))
  expect(dataRows(t)[0]!.textContent).toContain('Qwen chat')
})

test('28 V2a.6: the model filter does not match an id, neither a profile id nor a used-by id', async () => {
  const { main } = open('#/profiles/model')
  const t = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  const field = within(main).getByRole('searchbox', {
    name: en('model-profiles-filter-label'),
  })
  for (const id of [GEMMA_ID, INSTANCE_ID]) {
    fireEvent.change(field, { target: { value: id } })
    await waitFor(() => expect(dataRows(t), `no row for ${id}`).toHaveLength(0))
  }
})

test('28 V2a.6: sorting Model profile orders by name, not by id', async () => {
  const { main } = open('#/profiles/model')
  const t = await within(main).findByRole('table', {
    name: en('model-profiles-title'),
  })
  fireEvent.click(
    within(t).getByRole('button', { name: en('model-profiles-column-name') }),
  )
  const order = dataRows(t).map((r) => r.textContent ?? '')
  expect(order[0], 'Gemma garden sorts first by name').toContain('Gemma garden')
  expect(order[1]).toContain('Qwen chat')
})

// ── 28 V2a.7: no id in any text, label or title ───────────────────────

test.each([
  ['#/profiles/server'],
  ['#/profiles/instance'],
  ['#/profiles/model'],
])(
  '28 V2a.7: the list at %s shows no id in its text, labels or titles',
  async (hash) => {
    const { main } = open(hash)
    await within(main).findByRole('table')
    const ids = [SERVER_ID, GARAGE_ID, INSTANCE_ID, QWEN_ID, GEMMA_ID]
    const labels = [...document.querySelectorAll('[aria-label],[title]')].map(
      (el) =>
        `${el.getAttribute('aria-label') ?? ''} ${el.getAttribute('title') ?? ''}`,
    )
    for (const id of ids) {
      expect(document.body.textContent, `text holds ${id}`).not.toContain(id)
      expect(
        labels.some((l) => l.includes(id)),
        `a label holds ${id}`,
      ).toBe(false)
    }
  },
)

// ── 28 V2a.8: a long name is whole ───────────────────────────────────

test('28 V2a.8: a 64-character name with no space is the whole link text of its row', async () => {
  const { main } = open('#/profiles/server', {
    serverProfiles: [{ id: SERVER_ID, name: LONG_NAME, tags: [], usedBy: [] }],
    profileNames: {
      server: { [SERVER_ID]: LONG_NAME },
      instance: {},
      model: {},
    },
  })
  const link = await within(main).findByRole('link', { name: LONG_NAME })
  expect(link.textContent).toBe(LONG_NAME)
})

// ── 28 V2a round 3: the store's reads, the sessions, the focus ─────────

const NEW_ID = 'b2c3d4e5'
const NEW_ROW: ServerProfile = { id: NEW_ID, tags: [], usedBy: [] }
const NAMES_WITH_NEW: ProfileNamesBody = {
  ...NAMES,
  server: { ...NAMES.server, [NEW_ID]: 'New rig' },
}

/** Lets the pending reads of the page settle. */
async function flushTasks() {
  for (let i = 0; i < 2; i++) await new Promise((r) => setTimeout(r, 0))
}

/** The sign-in form of the page, as SignIn.test.tsx reads it. */
async function signInForm(main: HTMLElement) {
  const username = (await within(main).findByRole('textbox', {
    name: en('signin-username'),
  })) as HTMLInputElement
  const password = within(main).getByLabelText(en('signin-password'), {
    selector: 'input',
  }) as HTMLInputElement
  return {
    username,
    password,
    submit: within(main).getByRole('button', { name: en('signin-submit') }),
  }
}

test('28 V2a.1 (round 3): a names read asked while one is in flight runs once more after it, so a profile created meanwhile is named', async () => {
  const gate = deferred()
  let reads = 0
  let created = false
  const { bff, main } = open('#/profiles/server', {
    serverProfiles: () => reply(200, created ? [...SERVERS, NEW_ROW] : SERVERS),
    serverProfileCreate: () => {
      created = true
      return reply(201, { id: NEW_ID })
    },
    profileNames: () => {
      reads += 1
      if (reads === 2) return gate.promise
      return reply(200, created ? NAMES_WITH_NEW : NAMES)
    },
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  navigate('#/profiles/model')
  await waitFor(() => expect(namesReads(bff)).toHaveLength(2))
  navigate('#/profiles/server')
  await within(main).findByRole('link', { name: 'Edge rig' })
  fireEvent.click(
    within(main).getByRole('button', { name: en('server-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('server-profiles-new-title'),
  })
  fireEvent.change(within(form).getAllByRole('textbox')[0]!, {
    target: { value: NEW_ID },
  })
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await waitFor(() =>
    expect(bff.to('POST', '/api/profiles/server')).toHaveLength(1),
  )
  // The create waits for its names read before it moves (28 V2e.3): the list
  // stays while the read of the page change is held, and the queued read runs
  // after it, so the names it answers are the ones the new page shows.
  await waitFor(() =>
    expect(bff.to('POST', '/api/profiles/server')).toHaveLength(1),
  )
  expect(window.location.hash, 'the create waits for the names').toBe(
    '#/profiles/server',
  )
  expect(
    namesReads(bff),
    'the read asked while one is held is queued',
  ).toHaveLength(2)
  gate.resolve(reply(200, NAMES))
  await waitFor(() =>
    expect(window.location.hash).toBe(`#/profiles/server/${NEW_ID}`),
  )
  expect(
    namesReads(bff).length,
    'the queued read ran after the held one',
  ).toBeGreaterThanOrEqual(3)
  navigate('#/profiles/server')
  // The new row has no name of its own: the store's name is its only witness.
  expect(
    await within(main).findByRole('link', { name: 'New rig' }),
    'the profile created during the read is named',
  ).toBeTruthy()
})

test('28 V2a.1 (round 3): a read answered for the previous session is dropped: after signing in as another user, the old names are not shown', async () => {
  const gate = deferred()
  let names = 0
  let models = 0
  const { main } = open('#/profiles/server', {
    signIn: reply(200, { user: 'bob' }),
    modelProfiles: () => {
      models += 1
      return models === 1
        ? reply(401, { key: 'session-required', args: [] })
        : reply(200, MODELS)
    },
    profileNames: () => {
      names += 1
      if (names === 1) return reply(200, NAMES)
      if (names === 2) return gate.promise
      // Bob's names: the Used by reference of the model list reads his name.
      return reply(200, { ...NAMES, instance: { [INSTANCE_ID]: 'Day rig' } })
    },
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  navigate('#/profiles/model')
  await within(screen.getByRole('main')).findByText(en('signin-session-ended'))
  const { username, password, submit } = await signInForm(
    screen.getByRole('main'),
  )
  fireEvent.change(username, { target: { value: 'bob' } })
  fireEvent.change(password, { target: { value: 'secret' } })
  fireEvent.click(submit)
  // A reference, so the row's own name cannot answer for the store (28 V2a.2).
  expect(
    await within(screen.getByRole('main')).findByText('Day rig'),
    "bob's name of the reference is shown",
  ).toBeTruthy()
  gate.resolve(reply(200, NAMES))
  await flushTasks()
  expect(document.body.textContent, "alice's name is not shown").not.toContain(
    'Night rig',
  )
})

test('28 V2a.5 (round 3): a row whose own name the store lacks shows its own name, never Name not read', async () => {
  const { main } = open('#/profiles/server', {
    serverProfiles: [{ id: SERVER_ID, name: 'Own name', tags: [], usedBy: [] }],
    profileNames: { server: {}, instance: {}, model: {} },
  })
  expect(
    await within(main).findByRole('link', { name: 'Own name' }),
    'the row names itself',
  ).toBeTruthy()
  expect(main.textContent).not.toContain(en('name-unread'))
})

test('28 V2a.4 (round 3): the names Read again under names-failed, once it clears the failure, puts the focus on the page heading', async () => {
  let reads = 0
  const { bff, main } = open('#/profiles/server', {
    serverProfiles: [{ id: GARAGE_ID, tags: [], usedBy: [] }],
    profileNames: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, NAMES)
    },
  })
  const failed = await findShowingFailed(main)
  const again = within(failed.parentElement!).getByRole('button', {
    name: en('read-again'),
  })
  // The arrival focus is on the h1 already: the button takes it first, so a
  // focus that lands on the h1 is the read's doing.
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(namesReads(bff)).toHaveLength(2))
  await waitFor(() =>
    expect(showingFailed(main)[0] ?? null, 'the failure is gone').toBeNull(),
  )
  await waitFor(
    () =>
      // A plain query: getByRole recomputes the accessibility tree on every
      // poll, which is what stalled under the whole suite's load.
      expect(document.activeElement, 'the focus is on the h1 (as A9.2)').toBe(
        main.querySelector('h1'),
      ),
    { timeout: 6000 },
  )
})

/** The names-failed text that is showing: a visually hidden description is not one. */
function showingFailed(main: HTMLElement): HTMLElement[] {
  return within(main)
    .queryAllByText(en('names-failed'))
    .filter((el) => !el.closest('.visually-hidden'))
}

/** The one names-failed text showing, once it is there. */
async function findShowingFailed(main: HTMLElement): Promise<HTMLElement> {
  await waitFor(() => expect(showingFailed(main)).toHaveLength(1))
  return showingFailed(main)[0]!
}

const EMPTY_NAMES: ProfileNamesBody = { server: {}, instance: {}, model: {} }

/** The lists the names-failed line is shown above, with a refusal that reads the list again. */
const LINES = [
  {
    label: 'server',
    hash: '#/profiles/server',
    minus: en('server-profiles-delete-row', 'Garage box'),
    option: 'serverProfileDelete' as const,
    reply: () => reply(404, { key: 'client-no-server-profile', args: [] }),
  },
  {
    label: 'model',
    hash: '#/profiles/model',
    minus: en('model-profiles-delete-row', 'Gemma garden'),
    option: 'modelProfileDelete' as const,
    reply: () =>
      reply(404, {
        key: 'no-model-profile-named',
        args: ['Gemma garden'],
      }),
  },
  {
    label: 'instance',
    hash: '#/profiles/instance',
    minus: en('instance-profiles-delete-row', 'Night rig'),
    option: 'instanceProfileDelete' as const,
    reply: () =>
      reply(404, {
        key: 'no-instance-profile-named',
        args: ['Night rig'],
      }),
  },
]

for (const line of LINES) {
  test(`28 V2a.4 (round 3, ${line.label} list): the names-failed line is the empty status node above the table that the failure fills`, async () => {
    let reads = 0
    const { main } = open(line.hash, {
      profileNames: () => {
        reads += 1
        return reply(200, reads === 1 ? NAMES : EMPTY_NAMES)
      },
      [line.option]: line.reply,
    })
    const table = await within(main).findByRole('table')
    const before = [...main.querySelectorAll('[role="status"]')].filter(
      (el) =>
        (el.textContent ?? '') === '' &&
        Boolean(
          el.compareDocumentPosition(table) & Node.DOCUMENT_POSITION_FOLLOWING,
        ),
    )
    expect(
      before.length,
      'an empty status line above the table, before any failure',
    ).toBeGreaterThan(0)
    fireEvent.click(within(main).getByRole('button', { name: line.minus }))
    fireEvent.click(
      await within(main).findByRole('button', { name: en('confirm-delete') }),
    )
    const failed = await findShowingFailed(main)
    expect(
      before,
      'the names-failed text is in the node that was there before the failure',
    ).toContain(failed.closest('[role="status"]'))
  })
}

test('28 V2a.7 (round 3): in the failed-names state a reference that is unread shows no id in its text or labels', async () => {
  const { main } = open('#/profiles/server', {
    profileNames: { server: NAMES.server, instance: {}, model: NAMES.model },
  })
  await within(main).findByText(en('name-unread'))
  expect(main.textContent, 'the reference shows no id').not.toContain(
    INSTANCE_ID,
  )
  const labels = [...document.querySelectorAll('[aria-label],[title]')].map(
    (el) =>
      `${el.getAttribute('aria-label') ?? ''} ${el.getAttribute('title') ?? ''}`,
  )
  expect(labels.some((l) => l.includes(INSTANCE_ID))).toBe(false)
})

test('28 V2a.4 (round 5): a Read again pressed, failing again, leaves no focus request: a later successful read from a delete does not move the focus to the h1', async () => {
  // Read 1 and 2 leave SERVER_ID unnamed (the row that keeps names-failed on
  // screen); read 3, the delete's refusal re-read, names it.
  let reads = 0
  const partial: ProfileNamesBody = {
    server: { [GARAGE_ID]: 'Garage box' },
    instance: {},
    model: {},
  }
  const { bff, main } = open('#/profiles/server', {
    serverProfiles: [
      { id: SERVER_ID, tags: [], usedBy: [] },
      { id: GARAGE_ID, tags: [], usedBy: [] },
    ],
    serverProfileDelete: () =>
      reply(404, { key: 'client-no-server-profile', args: [] }),
    profileNames: () => {
      reads += 1
      return reads === 3 ? reply(200, NAMES) : reply(200, partial)
    },
  })
  const failed = await findShowingFailed(main)
  const again = within(failed.parentElement!).getByRole('button', {
    name: en('read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await waitFor(() =>
    expect(namesReads(bff), 'the pressed read ran').toHaveLength(2),
  )
  await waitFor(() => expect(showingFailed(main)).toHaveLength(1))
  const row = (
    await within(main).findByRole('link', { name: 'Garage box' })
  ).closest('tr')!
  fireEvent.click(within(row).getByRole('button'))
  fireEvent.click(
    await within(main).findByRole('button', { name: en('confirm-delete') }),
  )
  await waitFor(() =>
    expect(namesReads(bff), 'the delete re-read the names').toHaveLength(3),
  )
  await waitFor(() =>
    expect(showingFailed(main)[0] ?? null, 'the failure is gone').toBeNull(),
  )
  await flushTasks()
  expect(
    document.activeElement,
    'no focus request left by the failed press: the focus is not on the h1',
  ).not.toBe(within(main).getByRole('heading', { level: 1 }))
})

// ── 28 V2a designer review: B1 and B2 ───────────────────────────────────

const UNNAMED: Array<{
  label: string
  hash: string
  option: 'serverProfiles' | 'modelProfiles' | 'instanceProfiles'
  rows: unknown[]
  minus: string
}> = [
  {
    label: 'server',
    hash: '#/profiles/server',
    option: 'serverProfiles',
    rows: [{ id: GARAGE_ID, tags: [], usedBy: [INSTANCE_ID] }],
    minus: en('server-profiles-delete-row', en('name-unread')),
  },
  {
    label: 'model',
    hash: '#/profiles/model',
    option: 'modelProfiles',
    rows: [
      {
        id: GEMMA_ID,
        engine: 'llama.cpp',
        engineAvailable: true,
        engines: [{ id: 'llama.cpp', available: true }],
        usedBy: [],
        model: '',
      },
    ],
    minus: en('model-profiles-delete-row', en('name-unread')),
  },
  {
    label: 'instance',
    hash: '#/profiles/instance',
    option: 'instanceProfiles',
    rows: [{ id: INSTANCE_ID, server: SERVER_ID, models: [], usedBy: [] }],
    minus: en('instance-profiles-delete-row', en('name-unread')),
  },
]

for (const list of UNNAMED) {
  test(`28 V2a.4 (round 5, B1, ${list.label} list): the disabled minus of an unnamed row is described by names-failed, which is in the page`, async () => {
    const { main } = open(list.hash, {
      [list.option]: list.rows,
      profileNames: EMPTY_NAMES,
    })
    const minus = await within(main).findByRole('button', { name: list.minus })
    expect(minus.getAttribute('aria-disabled'), 'disabled').toBe('true')
    const described = (minus.getAttribute('aria-describedby') ?? '')
      .split(' ')
      .filter((id) => id !== '')
      .map((id) => document.getElementById(id)?.textContent ?? null)
    expect(described, 'the description points at names-failed').toContain(
      en('names-failed'),
    )
  })
}

test('28 V2a.4 (round 5, B2): the names Read again has a class of its own, with a bottom margin of a spacing token', async () => {
  const { main } = open('#/profiles/server', {
    serverProfiles: [{ id: GARAGE_ID, tags: [], usedBy: [] }],
    profileNames: EMPTY_NAMES,
  })
  const failed = await findShowingFailed(main)
  const again = within(failed.parentElement!).getByRole('button', {
    name: en('read-again'),
  })
  const own = [...again.classList].filter((c) => c !== 'secondary')
  expect(
    own,
    'a class of its own (the secondary button is shared)',
  ).not.toHaveLength(0)
  const css = readFileSync(join(import.meta.dirname, 'index.css'), 'utf8')
  const margined = own.some((c) =>
    new RegExp(
      `\\.${c}(?![\\w-])[^{]*\\{[^}]*margin-bottom:\\s*var\\(--space-\\d\\)`,
    ).test(css),
  )
  expect(margined, 'its rule sets margin-bottom to a spacing token').toBe(true)
})

test('28 V2a.1 (round 6): a form left by a page change while its create reads the names does not navigate once that read answers', async () => {
  const gate = deferred()
  let created = false
  const { bff, main } = open('#/profiles/server', {
    serverProfileCreate: () => {
      created = true
      return reply(201, { id: NEW_ID })
    },
    profileNames: () => (created ? gate.promise : reply(200, NAMES)),
  })
  await within(main).findByRole('link', { name: 'Edge rig' })
  fireEvent.click(
    within(main).getByRole('button', { name: en('server-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('server-profiles-new-title'),
  })
  fireEvent.change(within(form).getAllByRole('textbox')[0]!, {
    target: { value: NEW_ID },
  })
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await waitFor(() =>
    expect(namesReads(bff), 'the create reads the names').toHaveLength(2),
  )
  navigate('#/profiles/model')
  gate.resolve(reply(200, NAMES))
  await quiet(bff)
  expect(window.location.hash, 'the form left does not navigate').toBe(
    '#/profiles/model',
  )
})
