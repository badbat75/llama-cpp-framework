// Brief 28, slice V2d leftovers (the five points of the review that closed V2d):
// the names read's status while Read again runs (28 V2a.4, V2b.1), a failed read of
// the three profile pages and the entry page offering Read again (23 A3, A9.2),
// the instance profile page's failed read speaking of one profile (23 A5), the
// names-failed line of the server picker and of the instance page's profile section
// sitting in that section's one status line (26.12, 28 V2b.2), and the Server
// profiles list's cells and name column (22 D4.26, 28 V2a.8). The keys
// `names-reading` and `instance-profile-failed` are new (see the EN block of
// test/bff.ts); en_US.json does not hold them yet.
// Every fixture id is 8 hex digits and every name differs from its id.
// Test names cite the criterion first.
import { readFileSync } from 'node:fs'
import { join } from 'node:path'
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
  arrived,
  deferred,
  en,
  fakeBff,
  instanceProfileModelEntryDoc,
  modelProfileDoc,
  reply,
  serverProfileDoc,
  startAt,
  type BffOptions,
  type InstanceProfile,
  type ModelProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'
import {
  instanceHref,
  instanceProfileModelHref,
  modelProfileHref,
  serverProfileHref,
} from './route.ts'
import { useNamesStore } from './names.ts'

const PROFILE_ID = '9a8b7c6d'
const OTHER_PROFILE_ID = '2b3c4d5e'
const SERVER_ID = 'a1b2c3d4'
const OTHER_SERVER_ID = '5e6f7a8b'
const MODEL_ID = 'e5f6a7b8'
const OTHER_MODEL_ID = '0a1b2c3d'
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
  server: { [SERVER_ID]: SERVER_NAME, [OTHER_SERVER_ID]: OTHER_SERVER_NAME },
  instance: {
    [PROFILE_ID]: PROFILE_NAME,
    [OTHER_PROFILE_ID]: OTHER_PROFILE_NAME,
  },
  model: { [MODEL_ID]: MODEL_NAME, [OTHER_MODEL_ID]: OTHER_MODEL_NAME },
}

const SERVERS: ServerProfile[] = [
  { id: SERVER_ID, name: SERVER_NAME, tags: [], usedBy: [PROFILE_ID] },
  { id: OTHER_SERVER_ID, name: OTHER_SERVER_NAME, tags: [], usedBy: [] },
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
]

const INSTANCE_ROW = {
  id: INSTANCE_ID,
  label: INSTANCE_NAME,
  engine: 'llama.cpp',
  state: 'inactive',
  instanceProfile: PROFILE_ID,
}

/** The names read's gate: it fails until `held` is set, then waits on it. */
type Gate = { held: ReturnType<typeof deferred> | null }

const failure = () => reply(503, { key: 'client-unavailable', args: [] })

/** The app at a hash. A null gate answers the names as NAMES; a gate fails the
 *  names until the test sets `held`, then waits on it. */
function open(hash: string, gate: Gate | null, options: BffOptions = {}) {
  startAt(hash)
  fakeBff({
    profileNames: () =>
      gate === null
        ? reply(200, NAMES)
        : gate.held === null
          ? failure()
          : gate.held.promise,
    devices: DEVICES,
    serverProfiles: SERVERS,
    instanceProfiles: PROFILES,
    modelProfiles: MODELS,
    instances: [INSTANCE_ROW],
    ...options,
  })
  render(<App />)
  return screen.getByRole('main')
}

/** The instance profile's page document, named, listed by its instance. */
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

/** The model profile's page document, named, listed by the profile. */
function modelDoc() {
  return modelProfileDoc(
    {},
    { id: MODEL_ID, name: MODEL_NAME, usedBy: [PROFILE_ID] },
  )
}

/** The entry page: its own read, the profile and the server it runs. */
function entryOptions(
  instanceProfileModelEntry?: BffOptions['instanceProfileModelEntry'],
) {
  return {
    instanceProfile: () => profileDoc(),
    instanceProfileModelEntry:
      instanceProfileModelEntry ??
      (() =>
        reply(
          200,
          instanceProfileModelEntryDoc(
            {},
            { profile: PROFILE_ID, server: SERVER_ID, model: MODEL_ID },
          ),
        )),
  }
}

/** Presses the Read again the failed names left, and holds the names read until
 *  the test resolves it: the status line must say the names are being read. */
async function readAgainWhileReading(main: HTMLElement, gate: Gate) {
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  const held = deferred()
  gate.held = held
  fireEvent.click(again)
  const reading = await within(main).findByText(en('names-reading'))
  expect(
    reading.closest('[role="status"]'),
    'the names being read are said in a status line',
  ).not.toBeNull()
  await act(async () => {
    held.resolve(reply(200, NAMES))
  })
  await waitFor(() =>
    expect(within(main).queryByText(en('names-reading'))).toBeNull(),
  )
}

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── 2 and 3: the failed reads ───────────────────────────────────────────

test('23 A5 (28 V2b.2): a failed read of the instance profile page says the one profile could not be read, not the pool', async () => {
  const main = open(PROFILE_HASH, null, {
    instanceProfile: () => reply(503, { key: 'client-unavailable', args: [] }),
  })
  await within(main).findByText(en('instance-profile-failed'))
  expect(
    within(main).queryByText(en('instance-profiles-failed')),
    'the pool sentence is not the profile page’s',
  ).toBeNull()
  // The new text speaks of one profile: no plural, and no pool word.
  expect(en('instance-profile-failed')).not.toMatch(/profiles/)
})

test('23 A3 (28 V2b.2): a failed read of the server profile page offers Read again, which shows the page with the focus on the h1', async () => {
  let reads = 0
  const main = open(serverProfileHref(SERVER_ID), null, {
    serverProfile: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, serverProfileDoc({}, { name: SERVER_NAME }))
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // Focus the trigger first, so arrived() proves the press moved the focus.
  again.focus()
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: SERVER_NAME,
  })
  await arrived(h1, en('page-title', SERVER_NAME))
})

test('23 A3 (28 V2b.2): a failed read of the instance profile page offers Read again, which shows the page with the focus on the h1', async () => {
  let reads = 0
  const main = open(PROFILE_HASH, null, {
    instanceProfile: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : profileDoc()
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // Focus the trigger first, so arrived() proves the press moved the focus.
  again.focus()
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: PROFILE_NAME,
  })
  await arrived(h1, en('page-title', PROFILE_NAME))
})

test('23 A3 (28 V2b.2): a failed read of the model entry page offers Read again, which shows the page with the focus on the h1', async () => {
  let reads = 0
  const main = open(
    ENTRY_HASH,
    null,
    entryOptions(() => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(
            200,
            instanceProfileModelEntryDoc(
              {},
              { profile: PROFILE_ID, server: SERVER_ID, model: MODEL_ID },
            ),
          )
    }),
  )
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // Focus the trigger first, so arrived() proves the press moved the focus.
  again.focus()
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: MODEL_NAME,
  })
  await arrived(h1, en('page-title', MODEL_NAME))
})

// ── 1: the status line while Read again reads the names ─────────────────

test('28 V2a.4 (V2d rest 1): while Read again reads the names of the server profile list, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open('#/profiles/server', gate)
  await readAgainWhileReading(main, gate)
})

test('28 V2a.4 (V2d rest 1): while Read again reads the names of the instance profile list, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open('#/profiles/instance', gate)
  await readAgainWhileReading(main, gate)
})

test('28 V2a.4 (V2d rest 1): while Read again reads the names of the model profile list, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open('#/profiles/model', gate)
  await readAgainWhileReading(main, gate)
})

test('28 V2b.1 (V2d rest 1): while Read again reads the names of the server profile page, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open(serverProfileHref(SERVER_ID), gate, {
    serverProfile: () =>
      reply(200, serverProfileDoc({}, { name: SERVER_NAME })),
  })
  await readAgainWhileReading(main, gate)
})

test('28 V2b.1 (V2d rest 1): while Read again reads the names of the instance profile page, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open(PROFILE_HASH, gate, {
    instanceProfile: () => profileDoc(),
  })
  await readAgainWhileReading(main, gate)
})

test('28 V2b.1 (V2d rest 1): while Read again reads the names of the model profile page, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open(modelProfileHref(MODEL_ID), gate, {
    modelProfile: () => reply(200, modelDoc()),
  })
  await readAgainWhileReading(main, gate)
})

test('28 V2b.2 (V2d rest 1): while Read again reads the names of the entry page, the status line says they are being read', async () => {
  const gate: Gate = { held: null }
  const main = open(ENTRY_HASH, gate, entryOptions())
  await readAgainWhileReading(main, gate)
})

// ── 4: names-failed sits in the section's one status line ───────────────

test('28 V2b.3 (V2d rest 4): the server picker of the instance profile page says names-failed in its one status line, with one Read again and no plain paragraph', async () => {
  // The server names are read, all but the one the picker would offer (28 V2b.3):
  // the page's own references are named, so the page says nothing and the picker does.
  const main = open(PROFILE_HASH, null, {
    instanceProfile: () => profileDoc(),
    profileNames: reply(200, {
      ...NAMES,
      server: { [SERVER_ID]: SERVER_NAME },
    }),
  })
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-server-title'),
  })
  const section = heading.closest('section') as HTMLElement
  const said = await within(section).findByText(en('names-failed'))
  expect(
    said.closest('[role="status"]'),
    'names-failed is the section’s status line',
  ).not.toBeNull()
  expect(
    within(section).getAllByRole('status'),
    'the section keeps one status line',
  ).toHaveLength(1)
  expect(
    within(section).getAllByRole('button', { name: en('read-again') }),
    'one Read again in the section',
  ).toHaveLength(1)
  expect(
    within(main).getAllByRole('button', { name: en('read-again') }),
    'one Read again on the page',
  ).toHaveLength(1)
  // 90f: the other server profile has no name to offer, so the select holds the
  // one in use alone (90.22 d); the Open link is drawn, and the name link is not.
  const sel = within(section).getByRole('combobox') as HTMLSelectElement
  expect(sel.options, '90.22 (d): one option, the one in use').toHaveLength(1)
  expect(sel.value, '90.22 (d): the one in use is selected').toBe(SERVER_ID)
  expect(
    within(section)
      .getByRole('link', { name: en('instance-profile-server-open') })
      .getAttribute('href'),
    '90.22 (d): the Open link is drawn',
  ).toBe(serverProfileHref(SERVER_ID))
  expect(
    within(section).queryByRole('link', { name: SERVER_NAME }),
    '90.22 (d): no name link',
  ).toBeNull()
})

test('28 V2b.2 (V2d rest 4): the profile section of the instance page says names-failed in its one status line, with one Read again and no plain paragraph', async () => {
  // The instance profile's row has no name and the names read does not give it either:
  // the section's current name is unread (28 V2b.2).
  const main = open(instanceHref(INSTANCE_ID), null, {
    instanceProfiles: PROFILES.map((p) =>
      p.id === PROFILE_ID ? { ...p, name: null } : p,
    ),
    profileNames: reply(200, {
      ...NAMES,
      instance: { [OTHER_PROFILE_ID]: OTHER_PROFILE_NAME },
    }),
  })
  const heading = await within(main).findByRole('heading', {
    level: 2,
    name: en('instance-profile-title'),
  })
  const section = heading.closest('section') as HTMLElement
  const said = await within(section).findByText(en('names-failed'))
  expect(
    said.closest('[role="status"]'),
    'names-failed is the section’s status line',
  ).not.toBeNull()
  expect(
    within(section).getAllByRole('status'),
    'the section keeps one status line',
  ).toHaveLength(1)
  expect(
    within(section).getAllByRole('button', { name: en('read-again') }),
    'one Read again in the section',
  ).toHaveLength(1)
})

// ── 5: the Server profiles list's cells and name column (CSS) ───────────

const CSS = readFileSync(
  join(import.meta.dirname, 'index.css'),
  'utf8',
).replace(/\/\*[\s\S]*?\*\//g, '')

const norm = (v: string): string => v.replace(/\s+/g, ' ').trim()

/** Every rule of the sheet, by its selector parts and its declarations. */
const RULES = [...CSS.matchAll(/([^{}]+)\{([^{}]*)\}/g)].map((m) => ({
  parts: (m[1] ?? '').split(',').map((p) => norm(p)),
  decls: (m[2] ?? '')
    .split(';')
    .map((d) => norm(d))
    .filter((d) => d !== ''),
}))

/** The declarations of `prop` in the rules that name the selector `sel`. */
function declsFor(sel: string, prop: string): string[] {
  return RULES.filter((r) => r.parts.includes(sel)).flatMap((r) =>
    r.decls
      .filter((d) => d.startsWith(`${prop}:`))
      .map((d) => norm(d.slice(prop.length + 1))),
  )
}

test('22 D4.26 (V2d rest 5): the Tags cell of the Server profiles list keeps no nowrap, so its tags wrap at the ", " between them', () => {
  expect(
    declsFor('.server-profiles td:nth-child(2)', 'white-space'),
    'the tags cell declares no nowrap',
  ).not.toContain('nowrap')
})

test('22 D4.26 (V2d rest 5): the Used by cell of the Server profiles list keeps no nowrap, so it wraps', () => {
  expect(
    declsFor('.server-profiles td:nth-child(3)', 'white-space'),
    'the used-by cell declares no nowrap',
  ).not.toContain('nowrap')
})

test('28 V2a.8 (V2d rest 5): the name cell of the Server profiles list declares a minimum width of 8rem', () => {
  const widths = RULES.filter((r) =>
    r.parts.includes('.server-profiles td:first-child'),
  ).flatMap((r) =>
    r.decls
      .filter((d) => d.startsWith('min-width:'))
      .map((d) => norm(d.slice('min-width:'.length))),
  )
  expect(widths, 'the name cell takes min-width 8rem').toEqual(['8rem'])
})

// ── S1: the model page's failed first read offers Read again (23 A3) ─────

test('23 A3 (V2d S1): a failed first read of the model profile page offers Read again, which shows the page with the focus on the h1', async () => {
  let reads = 0
  const main = open(modelProfileHref(MODEL_ID), null, {
    modelProfile: () => {
      reads += 1
      return reads === 1
        ? reply(503, { key: 'client-unavailable', args: [] })
        : reply(200, modelDoc())
    },
  })
  const again = await within(main).findByRole('button', {
    name: en('read-again'),
  })
  // Focus the trigger first, so arrived() proves the press moved the focus.
  again.focus()
  fireEvent.click(again)
  const h1 = await within(main).findByRole('heading', {
    level: 1,
    name: MODEL_NAME,
  })
  await arrived(h1, en('page-title', MODEL_NAME))
})

// ── F: the names store reads as reading on its first render ─────────────

/** The names store's hook, its reading seen on every render. */
function NamesProbe({ seen }: { seen: boolean[] }) {
  const { reading } = useNamesStore(true, '#/profiles/server')
  seen.push(reading)
  return null
}

test('F 28 V2a.4 (V2d F): the names store reads as reading on its first render, so the status never says names-failed before the first read', () => {
  fakeBff({ profileNames: () => deferred().promise })
  const seen: boolean[] = []
  render(<NamesProbe seen={seen} />)
  expect(seen[0], 'the first render says the names are being read').toBe(true)
})

// ── C: the Used by cell of the Server profiles list (CSS) ────────────────

test('28 V2d C: the Used by cell of the Server profiles list keeps a minimum width of 8rem', () => {
  expect(declsFor('.server-profiles td:nth-child(3)', 'min-width')).toEqual([
    '8rem',
  ])
})
