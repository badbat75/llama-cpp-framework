// Brief 28, slice V2b, the server and model profile pages (fe/briefs/28-names.md,
// section 3): the h1 and title are the name (28 V2b.1), the states without a
// name (V2b.2), the references and the Used by row by name (V2b.3), the Delete
// question and its unavailable state (V2b.4), the refusal of a model's name key
// in the Save bar (V2b.6). Every fixture id is 8 hex digits and every name differs
// from its id, so a page that shows an id is caught. The names the pages read
// come from `profileNames` (the store, 28 V1e) unless a test says otherwise.
// The instance profile page, the entry page and the pickers are
// NamesPagesV2b2.test.tsx. Test names cite the criterion first, `28 V2b.n`.
import {
  act,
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
  DEVICES,
  deferred,
  en,
  fakeBff,
  isHidden,
  modelProfileDoc,
  quiet,
  reply,
  serverProfileDoc,
  startAt,
  navigate,
  type BffOptions,
  type ProfileNamesBody,
} from './test/bff.ts'
import { instanceProfileHref, serverProfileHref } from './route.ts'

const SERVER_ID = 'a1b2c3d4'
const OTHER_SERVER_ID = '5e6f7a8b'
const INSTANCE_ID = 'f0e1d2c3'
const MODEL_ID = 'e5f6a7b8'
const SERVER_NAME = 'Edge rig'
const OTHER_SERVER_NAME = 'Garage box'
const INSTANCE_NAME = 'Night rig'
/** The instance profile's name in the store's pool: a different name from its instance's (28 V2b.3). */
const INSTANCE_PROFILE_NAME = 'Night profile'
const MODEL_NAME = 'Qwen chat'
const SERVER_HASH = `#/profiles/server/${SERVER_ID}`
const MODEL_HASH = `#/profiles/model/${MODEL_ID}`

/** The instance list's row: the instance is labelled, its profile is named apart (28 V2b.3). */
const INSTANCE_ROW = {
  id: INSTANCE_ID,
  label: INSTANCE_NAME,
  engine: 'llama.cpp',
  state: 'inactive',
  instanceProfile: INSTANCE_ID,
}

/** The store's names: every profile of this file, each named apart from its id. */
const NAMES: ProfileNamesBody = {
  server: { [SERVER_ID]: SERVER_NAME, [OTHER_SERVER_ID]: OTHER_SERVER_NAME },
  instance: { [INSTANCE_ID]: INSTANCE_PROFILE_NAME },
  model: { [MODEL_ID]: MODEL_NAME },
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The app at a hash. The pages' own reads are the caller's; the lists are empty. */
function open(hash: string, options: BffOptions = {}) {
  startAt(hash)
  const bff = fakeBff({
    profileNames: NAMES,
    devices: DEVICES,
    instances: [INSTANCE_ROW],
    ...options,
  })
  render(<App />)
  return { bff, main: screen.getByRole('main') }
}

/** A server profile page's document, named, with no instance using it (Delete on). */
function serverDoc(extra: Record<string, unknown> = {}) {
  return serverProfileDoc(
    {},
    { name: SERVER_NAME, instance: null, usedBy: [], ...extra },
  )
}

/** A model profile page's document, named, no instance listing it. */
function modelDoc(extra: Record<string, unknown> = {}) {
  return modelProfileDoc(
    {},
    { id: MODEL_ID, name: MODEL_NAME, usedBy: [], ...extra },
  )
}

/** The elements that show `text` to a reader: not hidden, not visually hidden (the reason a disabled control names is one). */
function shownAs(main: HTMLElement, text: string): HTMLElement[] {
  return Array.from(main.querySelectorAll<HTMLElement>('*')).filter(
    (el) =>
      el.childElementCount === 0 &&
      el.textContent === text &&
      !isHidden(el) &&
      el.closest('.visually-hidden') === null,
  )
}

/** Where an id of the page is said: the text, the accessible names, the title. */
function idLeaks(main: HTMLElement, id: string): string[] {
  const leaks: string[] = []
  if ((main.textContent ?? '').includes(id)) leaks.push('text')
  for (const el of Array.from(main.querySelectorAll('[aria-label],[title]'))) {
    if (
      (el.getAttribute('aria-label') ?? '').includes(id) ||
      (el.getAttribute('title') ?? '').includes(id)
    )
      leaks.push(el.tagName.toLowerCase())
  }
  for (const el of Array.from(
    main.querySelectorAll('button,a,select,input,[role]'),
  )) {
    const labelledBy = el.getAttribute('aria-labelledby')
    if (!labelledBy) continue
    for (const ref of labelledBy.split(/\s+/)) {
      const target = document.getElementById(ref)
      if ((target?.textContent ?? '').includes(id)) leaks.push('labelledby')
    }
  }
  if (document.title.includes(id)) leaks.push('title')
  return leaks
}

function expectNoId(main: HTMLElement, id: string) {
  expect(idLeaks(main, id), 'no id in the text, a name or the title').toEqual(
    [],
  )
}

// ── Failure paths first ─────────────────────────────────────────────────

test('28 V2b.2: a server profile that answers 404 shows the server profile heading, the gone text and the back link, and no id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () =>
      reply(404, { key: 'no-server-profile-named', args: [] }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profile-heading'),
  })
  await within(main).findByText(en('server-profile-gone'))
  expect(
    within(main).getByRole('link', { name: en('server-profile-back') }),
  ).toBeTruthy()
  expectNoId(main, SERVER_ID)
})

test('28 V2b.2: a server profile whose name cannot be read shows the heading, names-failed and Read again, and no id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc({ name: null })),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profile-heading'),
  })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
  expectNoId(main, SERVER_ID)
})

test('28 V2b.2: the names-failed text sits in a status node that was in the page before the read answered', async () => {
  const pending = deferred()
  const { main } = open(SERVER_HASH, {
    serverProfile: () => pending.promise,
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profile-heading'),
  })
  const before = new Set(
    Array.from(document.querySelectorAll('[role="status"]')),
  )
  await act(async () => {
    pending.resolve(reply(200, serverDoc({ name: null })))
  })
  await within(main).findByText(en('names-failed'))
  const holder = Array.from(document.querySelectorAll('*')).find(
    (el) => el.childElementCount === 0 && el.textContent === en('names-failed'),
  )
  const status = holder?.closest('[role="status"]')
  expect(status, 'the text is in a role="status" node').toBeTruthy()
  expect(before.has(status!), 'the node existed before the text came').toBe(
    true,
  )
})

test('28 V2b.2: Read again after a read that names the profile moves the focus to the h1', async () => {
  let reads = 0
  const { main } = open(SERVER_HASH, {
    serverProfile: () => {
      reads += 1
      return reply(200, serverDoc(reads === 1 ? { name: null } : {}))
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: SERVER_NAME,
  })
  await waitFor(() => expect(document.activeElement).toBe(h1))
})

test('28 V2b.4: Delete is aria-disabled for a profile whose name cannot be read, and its aria-describedby resolves to names-failed', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc({ name: null })),
  })
  const del = await within(main).findByRole('button', {
    name: en('server-profile-delete'),
  })
  expect(del.getAttribute('aria-disabled')).toBe('true')
  const ids = (del.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
  expect(ids.length, 'the disabled Delete says why').toBeGreaterThan(0)
  const reason = ids.map((id) => document.getElementById(id)?.textContent ?? '')
  expect(reason.join(' ')).toBe(en('names-failed'))
  expect(shownAs(main, en('names-failed')), 'one visible status').toHaveLength(
    1,
  )
})

test('28 V2b.1: a late answer of the page of another profile is not shown on the page now open', async () => {
  const slow = deferred()
  const { bff, main } = open(SERVER_HASH, {
    serverProfile: (id) =>
      id === SERVER_ID
        ? slow.promise
        : reply(200, serverDoc({ name: OTHER_SERVER_NAME })),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profile-heading'),
  })
  navigate(serverProfileHref(OTHER_SERVER_ID))
  await within(main).findByRole('heading', {
    level: 1,
    name: OTHER_SERVER_NAME,
  })
  await act(async () => {
    slow.resolve(reply(200, serverDoc()))
    await new Promise((r) => setTimeout(r, 0))
  })
  await quiet(bff)
  expect(within(main).getByRole('heading', { level: 1 }).textContent).toBe(
    OTHER_SERVER_NAME,
  )
})

// ── The name ────────────────────────────────────────────────────────────

test('28 V2b.1: the server profile h1 is its name, and the title is the page title of that name, with no id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc()),
  })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NAME })
  // The title is set by an effect after the heading commits: wait for it.
  await waitFor(
    () => expect(document.title).toBe(en('page-title', SERVER_NAME)),
    { timeout: 4000 },
  )
  expectNoId(main, SERVER_ID)
})

test('28 V2b.1: while the first read runs the h1 is the server profile heading, and the name takes its place without moving the focus', async () => {
  const pending = deferred()
  const { main } = open(SERVER_HASH, {
    serverProfile: () => pending.promise,
  })
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: en('server-profile-heading'),
  })
  // The arrival focus is an effect: it has landed before the name arrives.
  await waitFor(() => expect(document.activeElement).toBe(h1))
  await act(async () => {
    pending.resolve(reply(200, serverDoc()))
  })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NAME })
  expect(document.activeElement).toBe(h1)
})

test('28 V2b.1: a name on the page itself wins over the names the store holds', async () => {
  const { main } = open(SERVER_HASH, {
    profileNames: { ...NAMES, server: { [SERVER_ID]: 'Stale name' } },
    serverProfile: () => reply(200, serverDoc()),
  })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NAME })
  expect(main.textContent ?? '').not.toContain('Stale name')
})

test('28 V2b.1: the model profile h1 is its name, and the title is the page title of that name, with no id', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc()),
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  // The title is set by an effect after the heading commits: wait for it.
  await waitFor(
    () => expect(document.title).toBe(en('page-title', MODEL_NAME)),
    { timeout: 4000 },
  )
  expectNoId(main, MODEL_ID)
})

test('28 V2b.2: a model profile that answers 404 shows the model profile heading and the gone text, with no id', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(404, { key: 'no-model-profile-named', args: [] }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('model-profile-heading'),
  })
  await within(main).findByText(en('model-profile-gone'))
  expectNoId(main, MODEL_ID)
})

test('28 V2b.2: a model profile whose name cannot be read shows the heading, names-failed and Read again, and no id', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc({ name: null })),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('model-profile-heading'),
  })
  await within(main).findByText(en('names-failed'))
  expectNoId(main, MODEL_ID)
})

// ── The references ──────────────────────────────────────────────────────

test('28 V2b.3: the server profile intro no longer carries the file name, and names no id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc()),
  })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NAME })
  expect(main.textContent ?? '').toContain(en('server-profile-intro'))
  expectNoId(main, SERVER_ID)
})

test('28 V2b.3: Used by links the instance profile by its name, its href the id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc({ usedBy: [INSTANCE_ID] })),
  })
  const link = await within(main).findByRole('link', {
    name: INSTANCE_PROFILE_NAME,
  })
  expect(link.getAttribute('href')).toBe(`#/profiles/instance/${INSTANCE_ID}`)
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.3 (93.2, amends the head row): the Used by table of a model profile links the instance profile by its name, read from the names store when the reply names none', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () =>
      reply(
        200,
        modelDoc({
          usedBy: [INSTANCE_ID],
          shadows: [
            {
              profile: INSTANCE_ID,
              profileName: '',
              id: '5e6f7a8b',
              name: MODEL_NAME,
            },
          ],
        }),
      ),
  })
  // 93.1: the head row is gone; the section's table names the profile in its
  // Instance profile column (the link's text is the name, not the id).
  const link = await waitFor(() => {
    const a = main.querySelector<HTMLAnchorElement>(
      'section[aria-labelledby="model-profile-used-by-title"] table.used-by td:nth-child(2) a',
    )
    expect(a, 'the Instance profile column of the Used by table').not.toBeNull()
    return a!
  })
  expect(link.textContent).toBe(INSTANCE_PROFILE_NAME)
  expect(link.getAttribute('href')).toBe(`#/profiles/instance/${INSTANCE_ID}`)
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.3 (88.22): Placement in names the instance profile of each Shadow, and its link goes to that instance profile', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () =>
      reply(
        200,
        modelDoc({
          usedBy: [INSTANCE_ID],
          shadows: [
            {
              profile: INSTANCE_ID,
              profileName: INSTANCE_PROFILE_NAME,
              id: '5e6f7a8b',
              name: MODEL_NAME,
            },
          ],
        }),
      ),
  })
  // 93.2 (amends 88.22): the Used by table names each Shadow's profile in its
  // Instance profile column. The query is scoped to that column: the same
  // profile is also linked from the configuration's fold line (93.6).
  const table = await waitFor(() => {
    const t = main.querySelector<HTMLElement>(
      'section[aria-labelledby="model-profile-used-by-title"] table.used-by',
    )
    expect(t, 'the Used by table of the model page').not.toBeNull()
    return t!
  })
  const links = [
    ...table.querySelectorAll<HTMLAnchorElement>('tbody td:nth-child(2) a'),
  ]
  expect(
    links.map((a) => a.textContent),
    'the Instance profile column names the profile',
  ).toEqual([INSTANCE_PROFILE_NAME])
  expect(
    links.map((a) => a.getAttribute('href')),
    'the link of the item goes to the instance profile',
  ).toEqual([instanceProfileHref(INSTANCE_ID)])
  expectNoId(main, INSTANCE_ID)
})

// ── Delete ──────────────────────────────────────────────────────────────

test('28 V2b.4: the Delete question of a server profile says its name, not its id', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc()),
  })
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('server-profile-delete'),
    }),
  )
  await screen.findByText(en('server-profile-delete-question', SERVER_NAME))
  expectNoId(main, SERVER_ID)
})

test('28 V2b.4: the Delete question of a model profile says its name, not its id', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc()),
  })
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('model-profile-delete'),
    }),
  )
  await screen.findByText(en('model-profile-delete-question', MODEL_NAME))
  expectNoId(main, MODEL_ID)
})

test('28 V2b.4: Delete of a model profile whose name cannot be read is aria-disabled, and its reason resolves to names-failed', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc({ name: null })),
  })
  const del = await within(main).findByRole('button', {
    name: en('model-profile-delete'),
  })
  expect(del.getAttribute('aria-disabled')).toBe('true')
  const ids = (del.getAttribute('aria-describedby') ?? '')
    .split(/\s+/)
    .filter(Boolean)
  expect(ids.length).toBeGreaterThan(0)
  expect(
    ids.map((id) => document.getElementById(id)?.textContent ?? '').join(' '),
  ).toBe(en('names-failed'))
  expect(shownAs(main, en('names-failed')), 'one visible status').toHaveLength(
    1,
  )
})

// ── The model's name key ────────────────────────────────────────────────

test('28 V2b.6: a model save refused with model-profile-name-key shows the key text in the Save bar alert, and marks no field', async () => {
  const { main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc()),
    modelProfileSave: () =>
      reply(422, { key: 'model-profile-name-key', args: ['name'] }),
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  const mode = within(main).getByRole('combobox', {
    name: en('model-profile-embedding-mode'),
  }) as HTMLSelectElement
  const other = Array.from(mode.options).find((o) => o.value !== mode.value)
  fireEvent.change(mode, { target: { value: other!.value } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  const alert = await within(main).findByText(
    en('api-model-profile-name-key', 'name'),
  )
  expect(alert.closest('[role="alert"]')).toBeTruthy()
  expect(mode.getAttribute('aria-invalid')).not.toBe('true')
})

// ── The render refusals and the create form (28 V2b.5, V2b.6) ───────────

/** The model page, dirtied, with its save answering a refusal of the render. */
async function renderRefusal(key: string, args: string[]) {
  const { bff, main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc()),
    modelProfileSave: () => reply(422, { key, args }),
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  const mode = within(main).getByRole('combobox', {
    name: en('model-profile-embedding-mode'),
  }) as HTMLSelectElement
  const other = Array.from(mode.options).find((o) => o.value !== mode.value)
  fireEvent.change(mode, { target: { value: other!.value } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  return { bff, main }
}

test('28 V2b.5: a render refusal device-outside maps its instance id to the instance name, and no id is shown', async () => {
  const { main } = await renderRefusal('model-profile-device-outside', [
    MODEL_NAME,
    INSTANCE_ID,
    'device',
    'GPU9',
  ])
  await within(main).findByText(
    en(
      'save-refused',
      en(
        'api-model-profile-device-outside',
        MODEL_NAME,
        INSTANCE_NAME,
        'device',
        'GPU9',
      ),
    ),
  )
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.5: a render refusal over-memory maps its instance id to the instance name, and no id is shown', async () => {
  const { main } = await renderRefusal('model-profile-over-memory', [
    MODEL_NAME,
    INSTANCE_ID,
    '2048',
    '1024',
  ])
  await within(main).findByText(
    en(
      'save-refused',
      en(
        'api-model-profile-over-memory',
        MODEL_NAME,
        INSTANCE_NAME,
        '2048',
        '1024',
      ),
    ),
  )
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.5: a render refusal model-missing maps its instance id to the instance name, and no id is shown', async () => {
  const { main } = await renderRefusal('model-profile-model-missing', [
    MODEL_NAME,
    INSTANCE_ID,
    '/models/x.gguf',
  ])
  await within(main).findByText(
    en(
      'save-refused',
      en(
        'api-model-profile-model-missing',
        MODEL_NAME,
        INSTANCE_NAME,
        '/models/x.gguf',
      ),
    ),
  )
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.6: a model create refused model-profile-name-key shows the key text in the form alert, and no id', async () => {
  // 22 C.1: a copy of a listed profile is the source, so the copy choice is
  // there and Create sends the POST.
  const bff = fakeBff({
    profileNames: NAMES,
    devices: DEVICES,
    modelProfiles: [
      {
        id: MODEL_ID,
        name: MODEL_NAME,
        engine: 'llama.cpp',
        engineAvailable: true,
        enabled: false,
        usedBy: [],
        model: '/models/qwen.gguf',
      },
    ],
    modelProfileCreate: () =>
      reply(422, { key: 'model-profile-name-key', args: ['name'] }),
  })
  startAt('#/profiles/model')
  render(<App />)
  const main = screen.getByRole('main')
  fireEvent.click(
    await within(main).findByRole('button', { name: en('model-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  fireEvent.change(
    within(form).getByRole('textbox', { name: en('model-profile-name') }),
    {
      target: { value: 'Qwen3-27B' },
    },
  )
  fireEvent.click(
    within(form).getByRole('radio', { name: en('model-source-copy') }),
  )
  fireEvent.change(
    within(form).getByRole('combobox', { name: en('model-profile-copy-from') }),
    { target: { value: MODEL_ID } },
  )
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await within(form).findByText(en('api-model-profile-name-key', 'name'))
  expect(bff.to('POST', '/api/profiles/model')).toHaveLength(1)
  expectNoId(main, MODEL_ID)
})

// ── Review round (fe/briefs/28-names.md 28 V2b.5, V2b.6) ─────────────────

test('28 V2b.5 (review item 1): a server save refused model-profile-over-memory names its instance by the instance list, and no id is shown', async () => {
  const { main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc()),
    serverProfileSave: () =>
      reply(422, {
        key: 'model-profile-over-memory',
        args: [MODEL_NAME, INSTANCE_ID, '2048', '1024'],
      }),
  })
  await within(main).findByRole('heading', { level: 1, name: SERVER_NAME })
  const batch = await within(main).findByRole('textbox', {
    name: 'Batch threads',
  })
  fireEvent.change(batch, { target: { value: '17' } })
  fireEvent.click(within(main).getByRole('button', { name: en('save-button') }))
  await within(main).findByText(
    en(
      'save-refused',
      en(
        'api-model-profile-over-memory',
        MODEL_NAME,
        INSTANCE_NAME,
        '2048',
        '1024',
      ),
    ),
  )
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.6 (review item 5): a model create refused model-profile-name-key with field name marks no field', async () => {
  const bff = fakeBff({
    profileNames: NAMES,
    devices: DEVICES,
    modelProfiles: [
      {
        id: MODEL_ID,
        name: MODEL_NAME,
        engine: 'llama.cpp',
        engineAvailable: true,
        enabled: false,
        usedBy: [],
        model: '/models/qwen.gguf',
      },
    ],
    modelProfileCreate: () =>
      reply(422, {
        key: 'model-profile-name-key',
        args: ['name'],
        field: 'name',
      }),
  })
  startAt('#/profiles/model')
  render(<App />)
  const main = screen.getByRole('main')
  fireEvent.click(
    await within(main).findByRole('button', { name: en('model-profiles-new') }),
  )
  const form = await within(main).findByRole('form', {
    name: en('model-profiles-new-title'),
  })
  const name = within(form).getByRole('textbox', {
    name: en('model-profile-name'),
  })
  fireEvent.change(name, { target: { value: 'Qwen3-27B' } })
  fireEvent.click(
    within(form).getByRole('radio', { name: en('model-source-copy') }),
  )
  fireEvent.change(
    within(form).getByRole('combobox', { name: en('model-profile-copy-from') }),
    { target: { value: MODEL_ID } },
  )
  fireEvent.click(
    within(form).getByRole('button', { name: en('create-button') }),
  )
  await within(form).findByText(en('api-model-profile-name-key', 'name'))
  expect(bff.to('POST', '/api/profiles/model')).toHaveLength(1)
  expect(name.getAttribute('aria-invalid'), 'the name is not marked').not.toBe(
    'true',
  )
})

test('28 V2b.2 (review B4): Read again on the server profile reads GET /api/profiles/names again', async () => {
  const { bff, main } = open(SERVER_HASH, {
    serverProfile: () => reply(200, serverDoc({ name: null })),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const before = bff.to('GET', '/api/profiles/names').length
  fireEvent.click(again)
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(before),
  )
})

test('28 V2b.2 (review B4): Read again on the model profile reads GET /api/profiles/names again', async () => {
  const { bff, main } = open(MODEL_HASH, {
    modelProfile: () => reply(200, modelDoc({ name: null })),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const before = bff.to('GET', '/api/profiles/names').length
  fireEvent.click(again)
  await waitFor(() =>
    expect(bff.to('GET', '/api/profiles/names').length).toBeGreaterThan(before),
  )
})

// ── Review round 3 (designer R1) ──────────────────────────────────────────

test('28 V2b.2 (round 3 R1): Read again on the server page with an unsaved edit keeps the edit and its dirty state, the form is not remounted, and success focuses the h1', async () => {
  let reads = 0
  const { main } = open(SERVER_HASH, {
    serverProfile: () => {
      reads += 1
      return reply(200, serverDoc(reads === 1 ? { name: null } : {}))
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const batch = within(main).getByRole('textbox', {
    name: 'Batch threads',
  }) as HTMLInputElement
  fireEvent.change(batch, { target: { value: '17' } })
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: SERVER_NAME,
  })
  const after = within(main).getByRole('textbox', {
    name: 'Batch threads',
  }) as HTMLInputElement
  expect(after, 'the form is not remounted').toBe(batch)
  expect(after.value, 'the edit is kept').toBe('17')
  expect(main.textContent ?? '', 'still dirty').toContain(en('save-unsaved'))
  expect(document.activeElement).toBe(h1)
})

test('28 V2b.2 (round 3 R1): a failed Read again on the server page keeps the edit and the focus on the button', async () => {
  let reads = 0
  const { bff, main } = open(SERVER_HASH, {
    serverProfile: () => {
      reads += 1
      return reads === 1
        ? reply(200, serverDoc({ name: null }))
        : reply(500, {})
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const batch = within(main).getByRole('textbox', {
    name: 'Batch threads',
  }) as HTMLInputElement
  fireEvent.change(batch, { target: { value: '17' } })
  again.focus()
  fireEvent.click(again)
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  await quiet(bff)
  expect(batch.value, 'the edit is kept').toBe('17')
  expect(document.activeElement).toBe(again)
})

test('28 V2b.2 (round 3 R1): Read again on the model page with an unsaved edit keeps the edit and its dirty state', async () => {
  let reads = 0
  const { main } = open(MODEL_HASH, {
    modelProfile: () => {
      reads += 1
      return reply(200, modelDoc(reads === 1 ? { name: null } : {}))
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const mode = within(main).getByRole('combobox', {
    name: en('model-profile-embedding-mode'),
  }) as HTMLSelectElement
  const other = Array.from(mode.options).find((o) => o.value !== mode.value)
  fireEvent.change(mode, { target: { value: other!.value } })
  fireEvent.click(again)
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  expect(
    within(main).getByRole('combobox', {
      name: en('model-profile-embedding-mode'),
    }),
    'the form is not remounted',
  ).toBe(mode)
  expect(mode.value, 'the edit is kept').toBe(other!.value)
  expect(main.textContent ?? '', 'still dirty').toContain(en('save-unsaved'))
})
