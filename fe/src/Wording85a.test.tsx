// Brief 85, slice 85a (fe/briefs/85-duplicate-entry.md, Part A): where each
// setting lives. One test per criterion 85.1 to 85.5; the test name cites the
// criterion. The English is the brief's, written here literally, so each test
// fails on the page as it stands today and goes green once strings/en_US.json
// holds the brief's words and the page shows them. Part B (85.6 to 85.13, the
// Duplicate) is slice 85b and is not tested here.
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
import { cardHeadingId } from './ModelProfileCards.tsx'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import strings from './strings/en_US.json'
import {
  MODEL_PROFILE_ID,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  quiet,
  reply,
  serverDoc,
  startAt,
  stubDialog,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

/** The instance profile and server profile every test opens. */
const PROFILE = 'office'
const SERVER = 'office-server'
const MODEL = MODEL_PROFILE_ID
const SECOND_MODEL = 'gemma-3-12b-it'

const POOL: InstanceProfile[] = [
  {
    id: PROFILE,
    server: SERVER,
    models: [MODEL, SECOND_MODEL],
    usedBy: ['default'],
  },
]

const SERVERS: ServerProfile[] = [
  { id: SERVER, tags: [], port: 8081 },
  { id: 'default', tags: [], port: 8080 },
]

const MODEL_POOL: ModelProfile[] = [
  {
    id: MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/Qwen3-27B.gguf',
  },
  {
    id: SECOND_MODEL,
    engine: 'llama.cpp',
    engineAvailable: true,
    enabled: true,
    usedBy: [PROFILE],
    model: '/m/gemma-3-12b-it.gguf',
  },
]

/** The names the model profile page reads for its instance profiles (28 V2b.3). */
const PROFILE_NAMES = {
  server: {},
  instance: { unassigned: 'Spare profile', default: 'Main profile' },
  model: {},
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

function text(el: Element | null | undefined): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

/** The links of a place, as their text and href. */
function links(el: Element): { text: string; href: string | null }[] {
  return [...el.querySelectorAll('a')].map((a) => ({
    text: text(a),
    href: a.getAttribute('href'),
  }))
}

/** The page's instance profile, read as the contract answers it (IP4). */
function instanceDoc() {
  return {
    id: PROFILE,
    server: SERVER,
    models: [
      { id: MODEL, keys: 10 },
      { id: SECOND_MODEL, keys: 0 },
    ],
    usedBy: ['default'],
    revision: 'r1',
  }
}

/** The instance profile page, loaded and quiet. */
async function instancePage() {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, instanceDoc()),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  startAt(instanceProfileHref(PROFILE))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: PROFILE })
  await quiet(bff)
  return { bff, main }
}

/** The model entry page of the pair, loaded and quiet. */
async function entryPage() {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, instanceDoc()),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc({}, { profile: PROFILE, server: SERVER }),
      ),
    modelProfile: () => reply(200, modelProfileDoc()),
    serverProfile: () => reply(200, serverDoc()),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
  })
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

/**
 * The model entry page with the names read the test gives (pending or failed),
 * loaded and quiet once its split paragraph is on the page.
 */
async function entryPageWithNames(profileNames: BffOptions['profileNames']) {
  const bff = fakeBff({
    instanceProfiles: POOL,
    instanceProfile: () => reply(200, instanceDoc()),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc({}, { profile: PROFILE, server: SERVER }),
      ),
    modelProfile: () => reply(200, modelProfileDoc()),
    serverProfile: () => reply(200, serverDoc()),
    serverProfiles: SERVERS,
    modelProfiles: MODEL_POOL,
    profileNames,
  })
  startAt(instanceProfileModelHref(PROFILE, MODEL))
  render(<App />)
  const main = screen.getByRole('main')
  await waitFor(() =>
    expect(
      main.querySelector('#instance-profile-entry-summary'),
    ).not.toBeNull(),
  )
  await quiet(bff)
  return { bff, main }
}

/** The model profile page of the model, with the usedBy and Shadows it is given. */
async function modelPage(
  usedBy: string[] = [],
  options = {},
  shadows: unknown[] = [],
) {
  const bff = fakeBff({
    profileNames: PROFILE_NAMES,
    modelProfile: () =>
      reply(200, {
        ...modelProfileDoc({}, { revision: 'r1', usedBy, shadows }),
        enabled: undefined,
      }),
    ...options,
  })
  startAt(modelProfileHref(MODEL))
  render(<App />)
  const main = screen.getByRole('main')
  await within(main).findByRole('heading', { level: 1, name: MODEL })
  await quiet(bff)
  return { bff, main }
}

/** The paragraph of the model page's head that says where the placement lives. */
function placementNote(main: HTMLElement, opening: string): HTMLElement {
  const note = [...main.querySelectorAll<HTMLElement>('p.intro')].find((p) =>
    text(p).startsWith(opening),
  )
  expect(note, `the note that starts with "${opening}"`).toBeDefined()
  return note!
}

/** Retired keys: the strings file no longer holds them (85.3, 85.4). */
function fileKeys(): string[] {
  return Object.keys(strings)
}

// ── 85.1: the instance profile page's section ───────────────────────────

test('85.1 (amended by 90.9, 90.14): the instance profile page names its section Configurations, its intro says what the settings are for, its first column is Configuration', async () => {
  const { main } = await instancePage()
  const section = within(main).getByRole('heading', {
    level: 2,
    name: 'Configurations',
  })
  const intro = section
    .closest('section')!
    .querySelector('p.intro') as HTMLElement | null
  expect(text(intro), 'the intro of the section, in the brief’s words').toBe(
    'The configurations every instance running this profile serves, in this order. A configuration is a model with its own context, GPUs, layers, batch and cache here: open one to set them, or use Add another configuration to serve the same model again with other settings.',
  )
  const table = section.closest('section')!.querySelector('table')
  expect(table, 'the section holds its table').not.toBeNull()
  const first = within(table as HTMLElement).getAllByRole('columnheader')[0]
  expect(text(first), 'the first column is Configuration').toBe('Configuration')
})

test('85.1: the old words Model profiles and Model profile are gone from the instance profile page', async () => {
  const { main } = await instancePage()
  expect(
    within(main).queryByRole('heading', { name: 'Model profiles' }),
    'no section named Model profiles',
  ).toBeNull()
  expect(main.textContent ?? '', 'no intro of the old wording').not.toContain(
    'Open one to set where it runs and its memory.',
  )
})

// ── 85.2: the add form's copy choice ────────────────────────────────────

/** Opens the add form of the Models section and returns it. */
async function openAdd(main: HTMLElement): Promise<HTMLElement> {
  fireEvent.click(
    await within(main).findByRole('button', {
      name: strings['instance-profile-models-add'],
    }),
  )
  return within(main).findByRole('form', {
    name: strings['instance-profile-models-add-title'],
  })
}

test("85.2: the copy choice of the add form reads Another entry's settings, and its hint says what is copied and what stays shared", async () => {
  const { main } = await instancePage()
  const form = await openAdd(main)
  within(form).getByRole('radio', {
    name: "Another entry's settings",
  })
  expect(
    within(form).getByText(
      "Its context, GPUs, layers, batch and cache are copied. The model profile's own settings are shared, not copied.",
    ),
    'the hint under the copy choice, in the brief words',
  ).toBeDefined()
})

test('85.2: the old copy wording is gone from the add form', async () => {
  const { main } = await instancePage()
  const form = await openAdd(main)
  expect(
    within(form).queryByRole('radio', { name: "Another model's settings" }),
    'the old label is not offered',
  ).toBeNull()
  expect(form.textContent ?? '', 'the old hint is not shown').not.toContain(
    'Every placement and memory setting of that entry is copied.',
  )
})

// ── 85.3: the entry page's head ─────────────────────────────────────────

test('85.3 (88.19, amended by 90.14): the entry page summary reads A configuration of the model in the instance profile, on the server profile, with both as links', async () => {
  const { main } = await entryPage()
  const summary = main.querySelector('#instance-profile-entry-summary')
  expect(text(summary), 'the summary in the brief’s words').toBe(
    `A configuration of ${MODEL} in the instance profile ${PROFILE}, on the server profile ${SERVER}.`,
  )
  expect(links(summary!)).toEqual([
    { text: PROFILE, href: instanceProfileHref(PROFILE) },
    { text: SERVER, href: serverProfileHref(SERVER) },
  ])
})

test('85.3 (88.20): the entry page has one paragraph, instance-profile-entry-split, of the split sentence and the hint to add another Shadow, with each link named and in its sentence', async () => {
  const { main } = await entryPage()
  const split = main.querySelector('#instance-profile-entry-split')
  expect(split, 'the split paragraph is on the page').not.toBeNull()
  expect(text(split), 'the two sentences, in the brief’s words').toBe(
    `This page sets this configuration's context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the model profile ${MODEL}, shared by every configuration of it. To serve this model again here with other hardware settings, use Add another configuration in the list of ${PROFILE}.`,
  )
  expect(
    links(split!),
    'two links: the model profile by its name, the instance profile by its name',
  ).toEqual([
    { text: MODEL, href: modelProfileHref(MODEL) },
    { text: PROFILE, href: instanceProfileHref(PROFILE) },
  ])
})

test('85.3: with the names not read (the read failed), the split paragraph and the duplicate hint link both names as Name not read, never an empty link', async () => {
  const { main } = await entryPageWithNames(() => reply(500, {}))
  const unread = (strings as Record<string, string>)['name-unread']
  const split = main.querySelector('#instance-profile-entry-split')
  expect(
    links(split!),
    'the model profile and the instance profile are linked, each as Name not read',
  ).toEqual([
    { text: unread, href: modelProfileHref(MODEL) },
    { text: unread, href: instanceProfileHref(PROFILE) },
  ])
  expect(
    text(split),
    'the hint reads its sentence with the link, not "list of ."',
  ).toContain(`use Add another configuration in the list of ${unread}.`)
})

test('85.3: while the names read is pending, the split paragraph and the duplicate hint are not rendered; once it answers, they show the names as links', async () => {
  let release: (r: Response) => void = () => {}
  const pending = new Promise<Response>((resolve) => {
    release = resolve
  })
  const { bff, main } = await entryPageWithNames(() => pending)
  expect(
    main.querySelector('#instance-profile-entry-split'),
    'no split paragraph while the first names read is awaited (28 V2a.3)',
  ).toBeNull()
  release(
    reply(200, {
      server: { [SERVER]: 'Office server' },
      instance: { [PROFILE]: 'Office profile' },
      model: { [MODEL]: 'Qwen3 27B' },
    }),
  )
  const split = await waitFor(() => {
    const el = main.querySelector<HTMLElement>('#instance-profile-entry-split')
    expect(el, 'the split paragraph once the names answer').not.toBeNull()
    return el!
  })
  await quiet(bff)
  expect(
    links(split),
    'the model profile and the instance profile, each by its name',
  ).toEqual([
    { text: 'Qwen3 27B', href: modelProfileHref(MODEL) },
    { text: 'Office profile', href: instanceProfileHref(PROFILE) },
  ])
  expect(text(split), 'no "list of ." sentence').not.toContain('list of .')
})

test('85.3: the retired key instance-profile-entry-model-link is gone, and no link reads Model profile followed by the name', async () => {
  const { main } = await entryPage()
  expect(
    fileKeys(),
    'the retired key is out of strings/en_US.json',
  ).not.toContain('instance-profile-entry-model-link')
  expect(
    links(main).map((l) => l.text),
    'no link reads Model profile followed by the model name',
  ).not.toContain(`Model profile ${MODEL}`)
})

// ── 85.4: the model profile page's note ─────────────────────────────────

test('88.22 (93.2, replaces 85.4): with Shadows, the Used by section gives the intro in the brief’s words, then one row per Shadow: its configuration, and its instance profile linked, in order', async () => {
  const { main } = await modelPage(['default', 'unassigned'], {}, [
    {
      profile: 'default',
      profileName: 'Main profile',
      id: '5e6f7a8b',
      name: MODEL,
    },
    {
      profile: 'unassigned',
      profileName: 'Spare profile',
      id: '9c0d1e2f',
      name: `${MODEL}_cp01`,
    },
  ])
  const section = main.querySelector<HTMLElement>(
    'section[aria-labelledby="model-profile-used-by-title"]',
  )
  expect(section, 'the Used by section of the model page').not.toBeNull()
  expect(
    text(section!.querySelector('p.intro') as HTMLElement),
    'the intro in the brief’s words',
  ).toBe(
    'Context, GPUs, layers, batch and cache are set in each configuration, not on this page.',
  )
  const table = section!.querySelector<HTMLElement>('table.used-by')
  expect(table, 'one table of the configurations').not.toBeNull()
  expect(
    [...table!.querySelectorAll<HTMLElement>('tbody td:first-child > a')].map(
      (a) => text(a),
    ),
    'one configuration per Shadow, in order',
  ).toEqual([MODEL, `${MODEL}_cp01`])
  expect(
    [...table!.querySelectorAll<HTMLElement>('tbody td:nth-child(2) a')].map(
      (a) => ({
        text: text(a),
        href: a.getAttribute('href'),
      }),
    ),
    'every instance profile is linked, not only the first',
  ).toEqual([
    { text: 'Main profile', href: instanceProfileHref('default') },
    { text: 'Spare profile', href: instanceProfileHref('unassigned') },
  ])
})

test('88.22 (replaces 85.4): with no Shadow the note says no instance profile serves the model and links Instance profiles', async () => {
  const { main } = await modelPage([])
  const note = placementNote(main, 'No instance profile serves this model yet')
  expect(text(note), 'the sentence in the brief’s words').toBe(
    'No instance profile serves this model yet: add it to one in Instance profiles, which asks the name clients select. Until then it is only a template.',
  )
  expect(links(note), 'the link goes to the instance profiles list').toEqual([
    { text: 'Instance profiles', href: '#/profiles/instance' },
  ])
})

test('88.22 (93.2, replaces 85.4): an instance profile whose name is not read is linked as Name not read', async () => {
  const { main } = await modelPage(
    ['default'],
    { profileNames: { server: {}, instance: {}, model: {} } },
    [{ profile: 'default', profileName: '', id: '5e6f7a8b', name: MODEL }],
  )
  const cell = main.querySelector<HTMLElement>(
    'section[aria-labelledby="model-profile-used-by-title"] table.used-by td:nth-child(2) a',
  )
  expect(cell, 'the Instance profile cell of the table').not.toBeNull()
  expect(text(cell!)).toBe((strings as Record<string, string>)['name-unread'])
  expect(cell!.getAttribute('href')).toBe(instanceProfileHref('default'))
})

test('85.4: the retired key model-profile-placement-link is gone from strings/en_US.json', () => {
  expect(
    fileKeys(),
    'the retired key is out of strings/en_US.json',
  ).not.toContain('model-profile-placement-link')
})

// ── 85.5: the KV cache card of the model profile page ───────────────────

test('85.5: the model profile page titles the cache card Cache reuse, in its heading and in its jump list, with its anchor kept', async () => {
  const { main } = await modelPage()
  const heading = document.getElementById(cardHeadingId('kv-cache'))
  expect(
    text(heading),
    'the card heading keeps its id and reads Cache reuse',
  ).toBe('Cache reuse')
  within(main).getByRole('heading', { level: 3, name: 'Cache reuse' })
  const jump = main.querySelector('#model-profile-jump-list')
  expect(
    [...(jump?.querySelectorAll('button') ?? [])].map((b) => text(b)),
    'the jump list names the card Cache reuse',
  ).toContain('Cache reuse')
  expect(
    within(main).queryByRole('heading', { level: 3, name: 'KV cache' }),
    'the model profile page has no KV cache card',
  ).toBeNull()
})

test('85.5: the cache card intro on the model profile page is the new sentence', async () => {
  await modelPage()
  const heading = document.getElementById(cardHeadingId('kv-cache'))
  const card = heading!.closest('section') as HTMLElement
  expect(
    text(card.querySelector('.intro')),
    'the intro says where the size and types are set',
  ).toBe(
    "How much of the last prompt's cache a new request may reuse. The cache's size and types are set with the context in each instance profile that lists this model.",
  )
})

test('85.5: the entry page keeps the card of its cache settings titled KV cache', async () => {
  const { main } = await entryPage()
  within(main).getByRole('heading', { level: 3, name: 'KV cache' })
  expect(
    within(main).queryByRole('heading', { level: 3, name: 'Cache reuse' }),
    'the entry page does not rename it',
  ).toBeNull()
})
