// Brief 28, slice V2b, the second group (fe/briefs/28-names.md, section 3): the
// instance profile page, the model entry page, the instance page's profile
// section and the pickers. The criteria are 28 V2b.1 to V2b.6 as the first group
// (NamesPagesV2b.test.tsx) states them: the h1 and title are the name, the states
// without a name, the references by name, the Delete state, and a refusal's
// profile args and reworded texts. A picker's option is its name, valued by the
// id, in the read's order, and a null-named profile is not offered (V2b.3).
// Every fixture id is 8 hex digits and every name differs from its id.
// Test names cite the criterion first, `28 V2b.n`.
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
  findText,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  navigate,
  quiet,
  reply,
  serverProfileDoc,
  flushEffects,
  settled,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'
import {
  instanceHref,
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'

const PROFILE_ID = '9a8b7c6d'
const OTHER_PROFILE_ID = '2b3c4d5e'
const NULLED_PROFILE_ID = '6f7a8b9c'
const SERVER_ID = 'a1b2c3d4'
const OTHER_SERVER_ID = '5e6f7a8b'
const NULLED_SERVER_ID = '7c8d9e0f'
const MODEL_ID = 'e5f6a7b8'
const OTHER_MODEL_ID = '0a1b2c3d'
const NULLED_MODEL_ID = '4d5e6f7a'
// An instance and an instance profile share an id with different names (28 V2b.3):
// the instance's name is its label in the instance list, never the profile pool's.
const INSTANCE_ID = PROFILE_ID
const PROFILE_NAME = 'Night profile'
const OTHER_PROFILE_NAME = 'Day profile'
const SERVER_NAME = 'Edge rig'
const OTHER_SERVER_NAME = 'Garage box'
const MODEL_NAME = 'Qwen chat'
const OTHER_MODEL_NAME = 'Gemma garden'
const INSTANCE_NAME = 'Loft'
const PROFILE_HASH = `#/profiles/instance/${PROFILE_ID}`
const ENTRY_HASH = instanceProfileModelHref(PROFILE_ID, MODEL_ID)

const NAMES: ProfileNamesBody = {
  server: {
    [SERVER_ID]: SERVER_NAME,
    [OTHER_SERVER_ID]: OTHER_SERVER_NAME,
  },
  instance: {
    [PROFILE_ID]: PROFILE_NAME,
    [OTHER_PROFILE_ID]: OTHER_PROFILE_NAME,
  },
  model: {
    [MODEL_ID]: MODEL_NAME,
    [OTHER_MODEL_ID]: OTHER_MODEL_NAME,
  },
}

const SERVERS: ServerProfile[] = [
  { id: SERVER_ID, name: SERVER_NAME, tags: [], usedBy: [PROFILE_ID] },
  { id: OTHER_SERVER_ID, name: OTHER_SERVER_NAME, tags: [], usedBy: [] },
  { id: NULLED_SERVER_ID, name: null, tags: [], usedBy: [] },
]

const PROFILES: InstanceProfile[] = [
  {
    id: PROFILE_ID,
    name: PROFILE_NAME,
    server: SERVER_ID,
    models: [MODEL_ID],
    usedBy: [INSTANCE_ID],
  },
  {
    id: OTHER_PROFILE_ID,
    name: OTHER_PROFILE_NAME,
    server: OTHER_SERVER_ID,
    models: [],
    usedBy: [],
  },
  {
    id: NULLED_PROFILE_ID,
    name: null,
    server: OTHER_SERVER_ID,
    models: [],
    usedBy: [],
  },
]

const MODELS: ModelProfile[] = [
  {
    id: MODEL_ID,
    name: MODEL_NAME,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [PROFILE_ID],
    model: '',
  },
  {
    id: OTHER_MODEL_ID,
    name: OTHER_MODEL_NAME,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '',
  },
  {
    id: NULLED_MODEL_ID,
    name: null,
    engine: 'llama.cpp',
    engineAvailable: true,
    usedBy: [],
    model: '',
  },
]

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

/** The app at a hash, its pools as the fixtures above unless the test says. */
function open(hash: string, options: BffOptions = {}) {
  startAt(hash)
  const bff = fakeBff({
    profileNames: NAMES,
    devices: DEVICES,
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfiles: MODELS,
    instances: [INSTANCE_ROW],
    ...options,
  })
  const view = render(<App />)
  const rerender = () => view.rerender(<App />)
  return { bff, main: screen.getByRole('main'), rerender }
}

/** The instance list's row: the instance is labelled INSTANCE_NAME (28 V2b.3). */
const INSTANCE_ROW = {
  id: INSTANCE_ID,
  label: INSTANCE_NAME,
  engine: 'llama.cpp',
  state: 'inactive',
  instanceProfile: PROFILE_ID,
}

/** The instance profile's page document (26 IP6, with its name). */
function profileDoc(extra: Record<string, unknown> = {}) {
  return reply(200, {
    id: PROFILE_ID,
    name: PROFILE_NAME,
    server: SERVER_ID,
    models: [{ id: MODEL_ID, keys: 2 }],
    usedBy: [INSTANCE_ID],
    revision: 'r1',
    ...extra,
  })
}

/** A model profile page's document, named, listed by the profile. */
function modelDoc() {
  return modelProfileDoc(
    {},
    { id: MODEL_ID, name: MODEL_NAME, usedBy: [PROFILE_ID] },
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
    for (const ref of (el.getAttribute('aria-labelledby') ?? '').split(/\s+/)) {
      if ((document.getElementById(ref)?.textContent ?? '').includes(id))
        leaks.push('labelledby')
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

/** The [text, value] pairs of a select's options, the placeholder not counted. */
function optionsOf(select: HTMLSelectElement): Array<[string, string]> {
  return Array.from(select.options)
    .filter((o) => o.value !== '')
    .map((o) => [o.textContent ?? '', o.value])
}

// ── The instance profile page: failure paths first ──────────────────────

test('28 V2b.2: an instance profile that answers 404 shows the instance profile heading, the gone text and the back link, and no id', async () => {
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () =>
      reply(404, { key: 'no-instance-profile-named', args: [] }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-heading'),
  })
  await within(main).findByText(en('instance-profile-gone'))
  expect(
    within(main).getByRole('link', { name: en('instance-profile-back') }),
  ).toBeTruthy()
  expectNoId(main, PROFILE_ID)
})

test('28 V2b.2: an instance profile whose name cannot be read shows the heading, names-failed and Read again, and no id', async () => {
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc({ name: null }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-heading'),
  })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
  expectNoId(main, PROFILE_ID)
})

// ── The instance profile page: the name and the references ──────────────

test('28 V2b.1: the instance profile h1 is its name, and the title is the page title of that name, with no id', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  await within(main).findByRole('heading', { level: 1, name: PROFILE_NAME })
  await waitFor(() =>
    expect(document.title).toBe(en('page-title', PROFILE_NAME)),
  )
  expectNoId(main, PROFILE_ID)
})

test('28 V2b.1: while the first read runs the h1 is the instance profile heading, and the name takes its place without moving the focus', async () => {
  const pending = deferred()
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => pending.promise,
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-heading'),
  })
  const focused = document.activeElement
  await act(async () => {
    pending.resolve(profileDoc())
  })
  await within(main).findByRole('heading', { level: 1, name: PROFILE_NAME })
  expect(document.activeElement).toBe(focused)
})

test('28 V2b.3, 90.19: the Server profile of the instance profile is named by the select (its selected option is the server profile by its name) and its Open link goes to the server profile by its id', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })) as HTMLSelectElement
  expect(select.selectedOptions[0]?.textContent).toBe(SERVER_NAME)
  const link = await within(main).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
  expect(link.getAttribute('href')).toBe(serverProfileHref(SERVER_ID))
  expectNoId(main, SERVER_ID)
})

test('28 V2b.3: Used by of the instance profile links each instance by its name', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  const link = await within(main).findByRole('link', { name: INSTANCE_NAME })
  expect(link.getAttribute('href')).toBe(instanceHref(INSTANCE_ID))
  expectNoId(main, INSTANCE_ID)
})

test('28 V2b.3: the model rows of the instance profile name each model profile, and no id is shown', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  // Brief 90.11: a configuration named like its model is a second link with that name, so the
  // Model cell (the second column) is queried, not the role by name.
  await within(main).findAllByRole('link', { name: MODEL_NAME })
  expect(
    main.querySelector('table tbody tr td:nth-child(2) a')?.textContent,
    'the Model cell names the model profile',
  ).toBe(MODEL_NAME)
  expectNoId(main, MODEL_ID)
})

// ── The pickers ─────────────────────────────────────────────────────────

test('28 V2b.3, 90.19: the server picker offers each server profile by its name, valued by its id, in the read order, the one the profile runs included in its place and selected, and offers no null-named one', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })) as HTMLSelectElement
  // The profile runs SERVER_ID: the picker lists it in its place (90.19), selected.
  const offered = optionsOf(select)
  expect(offered).toEqual([
    [SERVER_NAME, SERVER_ID],
    [OTHER_SERVER_NAME, OTHER_SERVER_ID],
  ])
  expect(select.value, '90.19 (a): the one in use is selected').toBe(SERVER_ID)
})

test('28 V2b.3: the add a model picker offers each model profile by its name, valued by its id, and offers no null-named one', async () => {
  const { main } = open(PROFILE_HASH, { instanceProfile: () => profileDoc() })
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-models-add-label'),
  })) as HTMLSelectElement
  // 83.2, 88.2: every named model of the pool, the listed one (MODEL_ID)
  // included, its text unmarked.
  expect(optionsOf(select)).toEqual([
    [MODEL_NAME, MODEL_ID],
    [OTHER_MODEL_NAME, OTHER_MODEL_ID],
  ])
})

test('28 V2b.5: a server switch refused with no-server-profile-named shows the reworded text, and no id', async () => {
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc(),
    instanceProfileServerSet: () =>
      reply(422, { key: 'no-server-profile-named', args: [OTHER_SERVER_ID] }),
  })
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-server-switch-label'),
  })) as HTMLSelectElement
  fireEvent.change(select, { target: { value: OTHER_SERVER_ID } })
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('instance-profile-server-switch'),
    }),
  )
  const shown = await within(main).findByText(en('api-no-server-profile-named'))
  // The refusal's own text; the picker's options are another test's (28 V2b.3).
  expect(shown.textContent ?? '').not.toContain(OTHER_SERVER_ID)
})

// ── The instance page's profile section ─────────────────────────────────

/** The instance page: the record runs the profile PROFILE_ID, the pool is PROFILES. */
function instancePage(options: BffOptions = {}) {
  return open(instanceHref(INSTANCE_ID), {
    instances: [
      {
        id: INSTANCE_ID,
        label: INSTANCE_NAME,
        engine: 'llama.cpp',
        state: 'inactive',
        instanceProfile: PROFILE_ID,
      },
    ],
    ...options,
  })
}

test("28 V2b.3: the instance page shows its instance profile by the profile name, the open link's href the id", async () => {
  const { main } = instancePage()
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })) as HTMLSelectElement
  // The selected option reads the profile's name, never its id (90.1, case (a) of 90.2).
  expect(select.selectedOptions[0]?.textContent).toBe(PROFILE_NAME)
  const link = await within(main).findByRole('link', {
    name: en('instance-profile-open'),
  })
  expect(link.getAttribute('href')).toBe(instanceProfileHref(PROFILE_ID))
  expectNoId(main, PROFILE_ID)
})

test('28 V2b.3: the instance page switch to an instance profile offers each profile by its name, valued by its id, and no null-named one', async () => {
  const { main } = instancePage()
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-switch-label'),
  })) as HTMLSelectElement
  // The page runs PROFILE_ID: the select lists it too, selected (90.1).
  expect(optionsOf(select)).toEqual([
    [PROFILE_NAME, PROFILE_ID],
    [OTHER_PROFILE_NAME, OTHER_PROFILE_ID],
  ])
})

// ── The model entry page ────────────────────────────────────────────────

/** The entry page: its own read, the model profile, the server profile (devices). */
function entryPage(options: BffOptions = {}) {
  return open(ENTRY_HASH, {
    instanceProfile: () => profileDoc(),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          { profile: PROFILE_ID, server: SERVER_ID, model: MODEL_ID },
        ),
      ),
    modelProfile: () => reply(200, modelDoc()),
    ...options,
  })
}

test('28 V2b.2: an entry whose profile is not listed shows its missing text with the names, and no id', async () => {
  const { main } = entryPage({
    instanceProfileModelEntry: () =>
      reply(404, { key: 'no-model-profile-named', args: [] }),
  })
  // 88.21: the sentence names the entry by the id of the address, never a name.
  await within(main).findByText(
    en('instance-profile-entry-missing', MODEL_ID, PROFILE_NAME),
  )
  expectNoId(main, PROFILE_ID)
})

test('28 V2b.1: the entry page h1 is the model profile name, with no id', async () => {
  const { main } = entryPage()
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  expectNoId(main, MODEL_ID)
})

test('28 V2b.3: the entry summary names the instance profile and the server profile', async () => {
  const { main } = entryPage()
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  expect(main.textContent ?? '').toContain(
    en('instance-profile-entry-summary', MODEL_NAME, PROFILE_NAME, SERVER_NAME),
  )
  expectNoId(main, PROFILE_ID)
  expectNoId(main, SERVER_ID)
})

test('28 V2b.3: the entry back link names the instance profile', async () => {
  const { main } = entryPage()
  const back = await within(main).findByRole('link', {
    name: en('instance-profile-entry-back', PROFILE_NAME),
  })
  expect(back.getAttribute('href')).toBe(instanceProfileHref(PROFILE_ID))
})

test('28 V2b.3: the entry model link names the model profile, its href the id', async () => {
  const { main } = entryPage()
  // 85.3: the model profile link sits in the split paragraph, named by the model.
  const split = await waitFor(() => {
    const el = main.querySelector('#instance-profile-entry-split')
    expect(el, 'the split paragraph is on the page').not.toBeNull()
    return el as HTMLElement
  })
  const link = await within(split).findByRole('link', {
    name: MODEL_NAME,
  })
  expect(link.getAttribute('href')).toBe(modelProfileHref(MODEL_ID))
})

test('28 V2b.3: the devices hint of the entry names the server profile', async () => {
  const { main } = entryPage()
  // 86.22b: the devices sentence is the hint of the GPUs fieldset in Common,
  // and the GPU card's intro is the entry intro, alone: two elements.
  await within(main).findByText(
    en('instance-profile-entry-devices-of', SERVER_NAME),
  )
  await findText(
    main,
    en(
      'instance-profile-entry-gpu-intro',
      en('instance-profile-entry-gpu-intro-link'),
    ),
  )
  expectNoId(main, SERVER_ID)
})

// ── The create picker of an instance profile ────────────────────────────

test('28 V2b.3: the copy picker of a new instance profile offers each profile by its name, valued by its id, and no null-named one', async () => {
  startAt('#/profiles/instance')
  fakeBff({
    profileNames: NAMES,
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfiles: MODELS,
  })
  render(<App />)
  const main = screen.getByRole('main')
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profiles-new'),
    }),
  )
  fireEvent.click(
    within(main).getByRole('radio', {
      name: en('instance-profile-source-copy'),
    }),
  )
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-copy-from'),
  })) as HTMLSelectElement
  expect(optionsOf(select)).toEqual([
    [PROFILE_NAME, PROFILE_ID],
    [OTHER_PROFILE_NAME, OTHER_PROFILE_ID],
  ])
})

test('28 V2b.1: a late answer for another instance profile is not shown on the profile now open', async () => {
  const slow = deferred()
  let reads = 0
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => {
      reads += 1
      return reads === 1
        ? slow.promise
        : reply(200, {
            id: OTHER_PROFILE_ID,
            name: OTHER_PROFILE_NAME,
            server: OTHER_SERVER_ID,
            models: [],
            usedBy: [],
            revision: 'r2',
          })
    },
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-heading'),
  })
  navigate(instanceProfileHref(OTHER_PROFILE_ID))
  await within(main).findByRole('heading', {
    level: 1,
    name: OTHER_PROFILE_NAME,
  })
  await act(async () => {
    slow.resolve(profileDoc())
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(within(main).getByRole('heading', { level: 1 }).textContent).toBe(
    OTHER_PROFILE_NAME,
  )
})

// ── Review round (fe/briefs/28-names.md 28 V2b.1 to V2b.3, V2b.5) ─────────

const NO_NAMES = { server: {}, instance: {}, model: {} }

test('28 V2b.1 (review item 2): Read again on an instance profile whose name was unread moves the focus to the h1 once the name is read', async () => {
  let reads = 0
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => {
      reads += 1
      return profileDoc(reads === 1 ? { name: null } : {})
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // The page's passive effects from the last commit run before the press: one
  // pending inside the click's render takes the handler's flag without moving
  // the focus (flushEffects, test/bff.ts), which a loaded run lets happen.
  await act(async () => {})
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: PROFILE_NAME,
  })
  await waitFor(() => expect(document.activeElement).toBe(h1))
})

test('28 V2b.2 (review B3): Read again that still finds the name unread keeps the focus on the button', async () => {
  const { bff, main } = open(PROFILE_HASH, {
    profileNames: NO_NAMES,
    instanceProfile: () => profileDoc({ name: null }),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await waitFor(() =>
    expect(bff.to('GET', `/api/profiles/instance/${PROFILE_ID}`)).toHaveLength(
      2,
    ),
  )
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(document.activeElement).toBe(again)
})

test('28 V2b.2 (review B4): Read again on an instance profile reads GET /api/profiles/names again', async () => {
  const { bff, main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc({ name: null }),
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

test('28 V2b.2 (review B5): an entry whose model name is unread shows the model heading, names-failed and Read again, and no id', async () => {
  const { main } = entryPage({
    profileNames: { server: NAMES.server, instance: NAMES.instance, model: {} },
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({}, { id: MODEL_ID, name: null, usedBy: [PROFILE_ID] }),
      ),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-entry-heading'),
  })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
  expectNoId(main, MODEL_ID)
})

test('28 V2b.2 (review B5): an entry whose profile name is unread has the back link say the kind heading alone', async () => {
  const { main } = entryPage({
    profileNames: { server: NAMES.server, instance: {}, model: NAMES.model },
    instanceProfile: () => profileDoc({ name: null }),
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  expect(
    within(main)
      .getByRole('link', { name: en('instance-profile-heading') })
      .getAttribute('href'),
  ).toBe(instanceProfileHref(PROFILE_ID))
  // Review round 3 (wording): the summary names the unread profile with the
  // name-unread text, the back link keeps the kind heading alone.
  expect(
    main.querySelector('#instance-profile-entry-summary')?.textContent,
  ).toBe(
    en(
      'instance-profile-entry-summary',
      MODEL_NAME,
      en('name-unread'),
      SERVER_NAME,
    ),
  )
})

test('28 V2b.3 (review item 4, 86.28): the entry page names its instance profile from the names store, and reads the profile once on arrival', async () => {
  // The profile document carries no name, so the summary's name can only come
  // from the names store. The one read is the one 86.28 asks for (the other
  // entries of the profile).
  const { bff, main } = entryPage({
    instanceProfile: () => profileDoc({ name: null }),
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  await waitFor(() =>
    expect(main.textContent ?? '').toContain(
      en(
        'instance-profile-entry-summary',
        MODEL_NAME,
        PROFILE_NAME,
        SERVER_NAME,
      ),
    ),
  )
  await quiet(bff)
  expect(
    bff.to('GET', `/api/profiles/instance/${PROFILE_ID}`),
    'the profile read once on arrival, not zero and not twice',
  ).toHaveLength(1)
})

test('28 V2b.3 (review A1): the add a model picker with only unnamed unlisted profiles says names-failed, not the none text', async () => {
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc(),
    // 83.2: names-failed now needs a pool with no named model at all, the
    // listed one (MODELS[0]) out of it.
    modelProfiles: [MODELS[2]!],
  })
  fireEvent.click(
    await within(main).findByRole('button', {
      name: en('instance-profile-models-add'),
    }),
  )
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).queryByText(en('instance-profile-models-add-none')),
  ).toBeNull()
})

test('28 V2b.3 (review A1): the Switch to server picker with only unnamed choices says names-failed', async () => {
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc(),
    serverProfiles: [SERVERS[0]!, SERVERS[2]!],
  })
  await within(main).findByRole('heading', { level: 1, name: PROFILE_NAME })
  await within(main).findByText(en('names-failed'))
})

test('28 V2b.3 (review A1): the Switch to instance profile picker with only unnamed choices says names-failed', async () => {
  const { main } = instancePage({
    instanceProfiles: [PROFILES[0]!, PROFILES[2]!],
  })
  await within(main).findByRole('heading', { level: 1, name: INSTANCE_NAME })
  await within(main).findByText(en('names-failed'))
})

test('28 V2b.3 (review A2): the instance page profile section, with the profile name unread, says names-failed under its link and offers Read again', async () => {
  const { main } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: [
      { ...PROFILES[0]!, name: null },
      PROFILES[1]!,
      PROFILES[2]!,
    ],
  })
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    })
  ).closest('section')!
  await within(section).findByText(en('names-failed'))
  expect(
    within(section).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('28 V2b.2 (review): a failed Read again on the instance profile shows instance-profiles-failed in the status, and the focus stays on the button', async () => {
  let reads = 0
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => {
      reads += 1
      return reads === 1 ? profileDoc({ name: null }) : reply(500, {})
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  again.focus()
  fireEvent.click(again)
  await within(main).findByText(en('instance-profiles-failed'))
  await waitFor(() => expect(document.activeElement).toBe(again))
})

test('28 V2b.3 (review): while the first names read is awaited, the references show no Name not read', async () => {
  const pending = deferred()
  const { main } = open(PROFILE_HASH, {
    profileNames: () => pending.promise,
    instanceProfile: () => profileDoc(),
  })
  await within(main).findByRole('heading', { level: 1, name: PROFILE_NAME })
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    main.textContent ?? '',
    'no name read yet, no Name not read',
  ).not.toContain(en('name-unread'))
  await act(async () => {
    pending.resolve(reply(200, NAMES))
  })
  await within(main).findByRole('link', {
    name: en('instance-profile-server-open'),
  })
})

// ── Review round 3 (designer R2, R3, S1, wording; reviewer N1, N2) ───────

test('28 V2b.2 (round 3 R3): an entry whose server name is unread shows names-failed and Read again', async () => {
  const { main } = entryPage({
    profileNames: { server: {}, instance: NAMES.instance, model: NAMES.model },
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  await within(main).findByText(en('names-failed'))
  expect(
    within(main).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('28 V2b.2 (round 3 R2): the entry names-failed line is a role=status that was in the page before the read answered', async () => {
  const pending = deferred()
  // Round 4 F4: the store leaves the model unnamed, so the line is the store's.
  const { main } = entryPage({
    profileNames: { server: NAMES.server, instance: NAMES.instance, model: {} },
    modelProfile: () => pending.promise,
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-entry-heading'),
  })
  const before = new Set(document.querySelectorAll('[role="status"]'))
  await act(async () => {
    pending.resolve(
      reply(
        200,
        modelProfileDoc({}, { id: MODEL_ID, name: null, usedBy: [PROFILE_ID] }),
      ),
    )
  })
  await within(main).findByText(en('names-failed'))
  const holder = Array.from(document.querySelectorAll('*')).find(
    (el) => el.childElementCount === 0 && el.textContent === en('names-failed'),
  )
  const status = holder?.closest('[role="status"]')
  expect(status, 'the text is in a role="status" node').toBeTruthy()
  expect(before.has(status!), 'the node was there before the text').toBe(true)
})

test('28 V2b.1 (round 3 R2): a successful Read again on the entry page moves the focus to the h1, never to body', async () => {
  let names = 0
  const { main, rerender } = entryPage({
    profileNames: () => {
      names += 1
      return reply(
        200,
        names === 1
          ? { server: NAMES.server, instance: NAMES.instance, model: {} }
          : NAMES,
      )
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  flushEffects(rerender)
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: MODEL_NAME,
  })
  // The focus moves after the name is painted: wait for it, not a tick.
  await settled(rerender, () => expect(document.activeElement).toBe(h1))
  expect(document.activeElement).not.toBe(document.body)
})

test('28 V2b.1 (round 3 R2): a successful Read again in the instance profile section never leaves the focus on body', async () => {
  const { main, rerender } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: [
      { ...PROFILES[0]!, name: null },
      PROFILES[1]!,
      PROFILES[2]!,
    ],
  })
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    })
  ).closest('section')!
  const again = await within(section).findByRole('button', {
    name: en('read-again'),
  })
  flushEffects(rerender)
  fireEvent.click(again)
  // The focus moves once the read answers: wait for that, not a tick.
  await settled(rerender, () =>
    expect(document.activeElement, 'the focus is not on body').not.toBe(
      document.body,
    ),
  )
})

test('28 V2b.2 (round 3 S1): with the profile unread and a reference unread, the instance profile page says names-failed once', async () => {
  const { main } = open(PROFILE_HASH, {
    profileNames: { server: {}, instance: {}, model: {} },
    instanceProfile: () => profileDoc({ name: null }),
  })
  await within(main).findByRole('button', { name: en('read-again') })
  expect(
    within(main).getAllByText(en('names-failed')),
    'one names-failed line',
  ).toHaveLength(1)
})

test('28 V2b.3 (round 3 S1): the instance page says names-failed once when its current profile is unread', async () => {
  const { main } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: [
      { ...PROFILES[0]!, name: null },
      PROFILES[1]!,
      PROFILES[2]!,
    ],
  })
  await within(main).findByRole('heading', { level: 1, name: INSTANCE_NAME })
  // Round 4 F3: the line waits for the pool, so the count is taken once it shows.
  await waitFor(() => {
    const lines = Array.from(main.querySelectorAll('*')).filter(
      (el) =>
        el.childElementCount === 0 && el.textContent === en('names-failed'),
    )
    expect(lines, 'one names-failed line on the page').toHaveLength(1)
  })
})

test('28 V2b.3 (round 3 N1): while the first names read is awaited, the entry page shows no Name not read and no empty link', async () => {
  const pending = deferred()
  const { main } = entryPage({ profileNames: () => pending.promise })
  await within(main).findByRole('heading', { level: 1 })
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(main.textContent ?? '').not.toContain(en('name-unread'))
  const empty = Array.from(main.querySelectorAll('a')).filter(
    (a) => (a.textContent ?? '').trim() === '',
  )
  expect(empty, 'no link without text').toHaveLength(0)
  await act(async () => {
    pending.resolve(reply(200, NAMES))
  })
})

test('28 V2b.1 (round 3 N2): Read again with only a reference unread moves the focus to the h1 only after the names read answered; still unread keeps the button', async () => {
  const pending = deferred()
  let calls = 0
  const { main } = open(PROFILE_HASH, {
    instanceProfile: () => profileDoc(),
    profileNames: () => {
      calls += 1
      return calls === 1
        ? reply(200, {
            server: {},
            instance: NAMES.instance,
            model: NAMES.model,
          })
        : pending.promise
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // The page's passive effects from the last commit run before the press: one
  // pending inside the click's render takes the handler's flag without moving
  // the focus (flushEffects, test/bff.ts), which a loaded run lets happen.
  await act(async () => {})
  again.focus()
  fireEvent.click(again)
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(document.activeElement, 'the focus waits for the names read').toBe(
    again,
  )
  await act(async () => {
    pending.resolve(reply(200, NAMES))
  })
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: PROFILE_NAME,
  })
  await waitFor(() => expect(document.activeElement).toBe(h1))
})

// ── Review round 4 (F1 to F4): the pickers, the focus, the section, the entry ──

/** The names reads the app has made so far (the store's GET). */
function namesReads(bff: ReturnType<typeof fakeBff>): number {
  return bff.to('GET', '/api/profiles/names').length
}

/** A Read again that leaves its reference unread: the names read runs, the
 *  button stays, and the focus stays on the button once the read has settled
 *  (round 4 F2). */
async function pressAgainStill(
  bff: ReturnType<typeof fakeBff>,
  again: HTMLElement,
) {
  const before = namesReads(bff)
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(namesReads(bff)).toBeGreaterThan(before))
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(again.isConnected, 'the button stays on the page').toBe(true)
  expect(document.activeElement, 'the focus stays on the button').toBe(again)
}

test('28 V2b.1 (round 4 F1): Read again in the Server profile picker, the current server named and only unnamed choices left, moves the focus to the h1 once the read names them all', async () => {
  let reads = 0
  const { bff, main } = open(PROFILE_HASH, {
    // The first read leaves the other choices unnamed; the Read again names them all.
    profileNames: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? {
              server: { [SERVER_ID]: SERVER_NAME },
              instance: NAMES.instance,
              model: NAMES.model,
            }
          : {
              server: {
                [SERVER_ID]: SERVER_NAME,
                [OTHER_SERVER_ID]: OTHER_SERVER_NAME,
                [NULLED_SERVER_ID]: 'Loft rig',
              },
              instance: NAMES.instance,
              model: NAMES.model,
            },
      )
    },
    serverProfiles: [
      { id: SERVER_ID, name: SERVER_NAME, tags: [], usedBy: [PROFILE_ID] },
      { id: OTHER_SERVER_ID, name: null, tags: [], usedBy: [] },
      { id: NULLED_SERVER_ID, name: null, tags: [], usedBy: [] },
    ],
    instanceProfile: () => profileDoc(),
  })
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: PROFILE_NAME,
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const before = namesReads(bff)
  // The page's passive effects from the last commit run before the press: one
  // pending inside the click's render takes the handler's flag without moving
  // the focus (flushEffects, test/bff.ts), which a loaded run lets happen.
  await act(async () => {})
  again.focus()
  fireEvent.click(again)
  await waitFor(() => expect(namesReads(bff)).toBeGreaterThan(before))
  await waitFor(() =>
    expect(document.activeElement, 'the focus is on the h1, not body').toBe(h1),
  )
})

test('28 V2b.2 (round 4 F2): Read again on the server profile page, its own name known and a reference unread, keeps the focus on the button', async () => {
  const { bff, main } = open(serverProfileHref(SERVER_ID), {
    profileNames: { server: NAMES.server, instance: {}, model: NAMES.model },
    serverProfile: () =>
      reply(
        200,
        serverProfileDoc(
          {},
          { name: SERVER_NAME, instance: null, usedBy: [PROFILE_ID] },
        ),
      ),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  await pressAgainStill(bff, again)
})

test('28 V2b.2 (round 4 F2): Read again on the model profile page, its own name known and a reference unread, keeps the focus on the button', async () => {
  const { bff, main } = open(modelProfileHref(MODEL_ID), {
    profileNames: { server: NAMES.server, instance: {}, model: NAMES.model },
    modelProfile: () => reply(200, modelDoc()),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  await pressAgainStill(bff, again)
})

test('28 V2b.2 (round 4 F2): Read again on the instance profile page, its own name known and a reference unread, keeps the focus on the button', async () => {
  const { bff, main } = open(PROFILE_HASH, {
    profileNames: { server: {}, instance: NAMES.instance, model: NAMES.model },
    instanceProfile: () => profileDoc(),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  await pressAgainStill(bff, again)
})

test('28 V2b.3 (round 4 F3): while the instance profile pool read is awaited, the profile section shows no names-failed and no Read again, though the names answered without the current name', async () => {
  const pending = deferred()
  const { bff, main } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: () => pending.promise,
  })
  await within(main).findByRole('heading', { level: 1, name: INSTANCE_NAME })
  await waitFor(() => expect(namesReads(bff)).toBeGreaterThan(0))
  await act(async () => {
    await new Promise((r) => setTimeout(r, 0))
  })
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    })
  ).closest('section')!
  expect(
    within(section).queryByText(en('names-failed')),
    'no names-failed line while the pool is awaited',
  ).toBeNull()
  expect(
    within(section).queryByRole('button', { name: en('read-again') }),
    'no Read again while the pool is awaited',
  ).toBeNull()
})

test('28 V2b.3 (round 4 F3): once the pool answers without the current name, the profile section says names-failed once, with Read again', async () => {
  const { main } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: [
      { ...PROFILES[0]!, name: null },
      PROFILES[1]!,
      PROFILES[2]!,
    ],
  })
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    })
  ).closest('section')!
  await waitFor(() =>
    expect(within(section).getAllByText(en('names-failed'))).toHaveLength(1),
  )
  expect(
    within(section).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('28 V2b.3 (round 4 F3): when the pool read fails, the profile section says names-failed with Read again', async () => {
  const { main } = instancePage({
    profileNames: NO_NAMES,
    instanceProfiles: reply(500, {}),
  })
  const section = (
    await within(main).findByRole('heading', {
      level: 2,
      name: en('instance-profile-title'),
    })
  ).closest('section')!
  await within(section).findByText(en('names-failed'))
  expect(
    within(section).getByRole('button', { name: en('read-again') }),
  ).toBeTruthy()
})

test('28 V2b.2 (round 4 F4): an entry whose model document says name null, the names store naming it, shows no names-failed and no Read again', async () => {
  const pending = deferred()
  const { main } = entryPage({
    modelProfile: () => pending.promise,
  })
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
  await act(async () => {
    pending.resolve(
      reply(
        200,
        modelProfileDoc({}, { id: MODEL_ID, name: null, usedBy: [PROFILE_ID] }),
      ),
    )
    await new Promise((r) => setTimeout(r, 0))
  })
  expect(
    within(main).queryByText(en('names-failed')),
    'the store is the authority: no names-failed',
  ).toBeNull()
  expect(
    within(main).queryByRole('button', { name: en('read-again') }),
  ).toBeNull()
})

test('28 V2b.2 (round 4 F4): an entry whose model name the store does not give shows names-failed, and Read again reads the store and clears it', async () => {
  let reads = 0
  const { main } = entryPage({
    profileNames: () => {
      reads += 1
      return reply(
        200,
        reads === 1
          ? { server: NAMES.server, instance: NAMES.instance, model: {} }
          : NAMES,
      )
    },
    modelProfile: () =>
      reply(
        200,
        modelProfileDoc({}, { id: MODEL_ID, name: null, usedBy: [PROFILE_ID] }),
      ),
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  await within(main).findByText(en('names-failed'))
  fireEvent.click(again)
  await waitFor(() =>
    expect(within(main).queryByText(en('names-failed'))).toBeNull(),
  )
  expect(
    within(main).queryByRole('button', { name: en('read-again') }),
  ).toBeNull()
  await within(main).findByRole('heading', { level: 1, name: MODEL_NAME })
})

// ── 120 FU120.8: the entry page's fallback heading is "Configuration" ──

test('120 FU120.8: an entry whose model name is unread has the h1 Configuration, not Model profile', async () => {
  const { main } = entryPage({
    profileNames: { server: NAMES.server, instance: NAMES.instance, model: {} },
  })
  await within(main).findByRole('heading', { level: 1, name: 'Configuration' })
  expect(
    within(main).queryByRole('heading', {
      level: 1,
      name: en('model-profile-heading'),
    }),
  ).toBeNull()
})

test('120 FU120.8: an entry that answers 404 has the h1 Configuration too', async () => {
  const { main } = entryPage({
    instanceProfileModelEntry: () =>
      reply(404, { key: 'no-model-profile-named', args: [] }),
  })
  await within(main).findByRole('heading', {
    level: 1,
    name: en('instance-profile-entry-heading'),
  })
})

test('120 FU120.8: a named Shadow still shows its own name as the h1', async () => {
  const { main } = entryPage({
    profileNames: { server: NAMES.server, instance: NAMES.instance, model: {} },
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: PROFILE_ID,
            server: SERVER_ID,
            model: MODEL_ID,
            name: 'Qwen fast',
          },
        ),
      ),
  })
  await within(main).findByRole('heading', { level: 1, name: 'Qwen fast' })
})

test('120 FU120.8: the new string is Configuration in the harness mirror', () => {
  expect(en('instance-profile-entry-heading')).toBe('Configuration')
})
