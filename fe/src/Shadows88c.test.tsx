// Brief 88, slice 88c (fe/briefs/88-shadows.md, criteria 88.19 to 88.21, 88.27,
// 88.29): the entry page is keyed by the Shadow id, its h1 is the Shadow's name,
// the name is read only, and the sentences say the Shadow's own settings and the
// original's model profile. The test name cites the criterion.
//
// Not pinned here (jsdom draws no boxes and applies no sheet): the monospace of
// the name in 88.19, the 320 px and UX states of 88.30 (the UX check runs them,
// see Shadows88cUx.test.ts).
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
import strings from './strings/en_US.json'
import {
  instanceProfileHref,
  instanceProfileModelHref,
  modelProfileHref,
} from './route.ts'
import {
  accName,
  en,
  fakeBff,
  held,
  instanceProfileModelEntryDoc,
  quiet,
  reply,
  startAt,
  type InstanceProfile,
  type ProfileNamesBody,
  type ServerProfile,
} from './test/bff.ts'

// ── The fixture ─────────────────────────────────────────────────────────

const PROFILE = 'coder'
/** The model profiles: SOURCE and OTHER are originals, named in the store. */
const SOURCE = '1ffa699d' // named Qwen3-27B
const OTHER = '3c8d52be' // named Gemma3-4B
/** The Shadows of PROFILE, in the record's order. */
const SHADOW_A = '5e6f7a8b' // a Shadow of SOURCE, named Qwen3-27B
const SHADOW_B = '9c0d1e2f' // a Shadow of SOURCE, named Qwen3-27B_cp01
const SHADOW_OTHER = '4a5b6c7d' // a Shadow of OTHER, named Gemma3-4B
/** An id no Shadow of the profile has (a removed one, a stale link). */
const UNKNOWN = 'deadbeef'

const SERVERS: ServerProfile[] = [{ id: 'default', tags: [], port: 8080 }]

const NAMES: ProfileNamesBody = {
  server: { default: 'Default' },
  instance: { [PROFILE]: 'Coder' },
  model: { [SOURCE]: 'Qwen3-27B', [OTHER]: 'Gemma3-4B' },
}

const POOL: InstanceProfile[] = [
  { id: PROFILE, server: 'default', models: [SOURCE, OTHER], usedBy: [] },
]

type Row = {
  id: string
  name: string
  shadowOf: { id: string; name: string }
  keys: number
}

function row(id: string, name: string, original: string): Row {
  return {
    id,
    name,
    shadowOf: { id: original, name: NAMES.model[original] ?? original },
    keys: 0,
  }
}

const ROWS: Row[] = [
  row(SHADOW_A, 'Qwen3-27B', SOURCE),
  row(SHADOW_B, 'Qwen3-27B_cp01', SOURCE),
  row(SHADOW_OTHER, 'Gemma3-4B', OTHER),
]

/** The page's read of PROFILE: its rows, in the record's order. */
function doc(): Record<string, unknown> {
  return {
    id: PROFILE,
    server: 'default',
    models: ROWS,
    usedBy: [],
    revision: 'r1',
  }
}

/** The entry of a Shadow of the record, as GET .../models/{m} answers it (88.19). */
function entryOf(profile: string, shadow: string) {
  const r = ROWS.find((x) => x.id === shadow)!
  return instanceProfileModelEntryDoc(
    {},
    { profile, model: r.shadowOf.id, name: r.name, shadowOf: r.shadowOf },
  )
}

/** A Shadow of the record answers 200; any other id answers 404 (88.21). */
function entryRoute(profile: string, model: string) {
  if (ROWS.some((x) => x.id === model))
    return reply(200, entryOf(profile, model))
  return reply(404, {
    key: 'no-instance-profile-model',
    args: [profile, model],
  })
}

beforeEach(() => startAt(''))

afterEach(() => {
  cleanup()
  vi.unstubAllGlobals()
  startAt('')
})

// ── Helpers ─────────────────────────────────────────────────────────────

/** The app on `hash`, the entry or the list, read and quiet. */
async function mount(hash: string, options: Record<string, unknown> = {}) {
  startAt(hash)
  const bff = fakeBff({
    instanceProfiles: POOL,
    serverProfiles: SERVERS,
    profileNames: NAMES,
    instanceProfile: () => reply(200, doc()),
    instanceProfileModelEntry: entryRoute,
    ...options,
  })
  render(<App />)
  const main = screen.getByRole('main')
  return { bff, main }
}

/** The entry of a Shadow, read: its h1 is the Shadow's name. */
async function entryPage(shadow: string, name: string) {
  const { bff, main } = await mount(instanceProfileModelHref(PROFILE, shadow))
  await within(main).findByRole('heading', { level: 1, name })
  await quiet(bff)
  return { bff, main }
}

/** The text of an element, folded. */
function text(el: Element | null): string {
  return (el?.textContent ?? '').replace(/\s+/g, ' ').trim()
}

// ── 88.21: an unknown Shadow id (failure path first) ────────────────────

test('88.21: an unknown Shadow id says so with the id from the address, and the back link to the instance profile stays', async () => {
  const { main, bff } = await mount(instanceProfileModelHref(PROFILE, UNKNOWN))
  await within(main).findByText(
    en('instance-profile-entry-missing', UNKNOWN, 'Coder'),
  )
  await quiet(bff)
  const back = main.querySelector<HTMLAnchorElement>('p.model-profile-back a')
  expect(back, 'the back link is present').not.toBeNull()
  expect(back!.getAttribute('href')).toBe(instanceProfileHref(PROFILE))
  expect(back!.textContent).toBe(en('instance-profile-entry-back', 'Coder'))
})

test('88.27: the old address of an entry keyed by the model id answers the missing sentence, and the address stays (no redirect)', async () => {
  const { main } = await mount(instanceProfileModelHref(PROFILE, SOURCE))
  await within(main).findByText(
    en('instance-profile-entry-missing', SOURCE, 'Coder'),
  )
  expect(window.location.hash).toBe(instanceProfileModelHref(PROFILE, SOURCE))
})

// ── 88.19: the entry page's head ────────────────────────────────────────

test('88.19: the h1 of a Shadow entry is the Shadow name, read from the entry', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  expect(within(main).getByRole('heading', { level: 1 }).textContent).toBe(
    'Qwen3-27B_cp01',
  )
})

test('88.19: the summary says a Shadow of the original, in the instance profile, on the server profile', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  await waitFor(() =>
    expect(text(main.querySelector('#instance-profile-entry-summary'))).toBe(
      en('instance-profile-entry-summary', 'Qwen3-27B', 'Coder', 'Default'),
    ),
  )
})

test('88.19: the Shadow name is read only: no input holds it and no control renames it', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  expect(
    [...main.querySelectorAll('input')].map((i) => i.value),
    'no input holds the name',
  ).not.toContain('Qwen3-27B_cp01')
  expect(
    [...main.querySelectorAll('button')].filter((b) =>
      /rename/i.test(accName(b)),
    ),
    'no rename control',
  ).toHaveLength(0)
})

test('88.19: the locked line under the summary says the name is fixed when a Shadow is added', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  await within(main).findByText(
    en('instance-profile-entry-name-locked', 'Qwen3-27B_cp01'),
  )
})

test('88.19: the model-info read of a Shadow entry is asked with the original id, never the Shadow id', async () => {
  const { bff } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  await waitFor(() =>
    expect(
      bff.to('GET', `/api/profiles/model/${SOURCE}`).length,
    ).toBeGreaterThan(0),
  )
  expect(
    bff.to('GET', `/api/profiles/model/${SHADOW_B}`),
    'no read of the Shadow id as a model profile',
  ).toHaveLength(0)
})

// ── 88.20: what the page sets ───────────────────────────────────────────

test('88.20: the split paragraph says this Shadow sets its own placement, and links the original model profile', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  await waitFor(() =>
    expect(text(main.querySelector('#instance-profile-entry-split'))).toContain(
      en('instance-profile-entry-split', 'Qwen3-27B'),
    ),
  )
  const link = main.querySelector<HTMLAnchorElement>(
    `#instance-profile-entry-split a[href="${modelProfileHref(SOURCE)}"]`,
  )
  expect(link, 'the split links the model profile').not.toBeNull()
  expect(link!.textContent).toBe('Qwen3-27B')
})

test('88.20: the hint says to add another Shadow in the list, and links the instance profile page', async () => {
  const { main } = await entryPage(SHADOW_B, 'Qwen3-27B_cp01')
  await waitFor(() =>
    expect(text(main.querySelector('#instance-profile-entry-split'))).toContain(
      en('instance-profile-entry-duplicate-hint', 'Coder'),
    ),
  )
  const link = main.querySelector<HTMLAnchorElement>(
    `#instance-profile-entry-split a[href="${instanceProfileHref(PROFILE)}"]`,
  )
  expect(link, 'the hint links the instance profile').not.toBeNull()
  expect(link!.textContent).toBe('Coder')
})

test('88.20: the copy panel lists the other Shadows of the profile by their own names', async () => {
  const { main } = await entryPage(SHADOW_A, 'Qwen3-27B')
  fireEvent.click(
    within(main).getByRole('button', {
      name: en('instance-profile-entry-copy-open'),
    }),
  )
  const select = (await within(main).findByRole('combobox', {
    name: en('instance-profile-entry-copy-from'),
  })) as HTMLSelectElement
  const names = [...select.options].map((o) => (o.textContent ?? '').trim())
  expect(names, 'the other Shadows by their names').toEqual(
    expect.arrayContaining(['Qwen3-27B_cp01', 'Gemma3-4B']),
  )
})

// ── 88.27: the links built by the page use the Shadow id ────────────────

test('88.27: a row link of the list addresses the entry by the Shadow id (green guard: built by 88a)', async () => {
  const { main } = await mount(instanceProfileHref(PROFILE))
  const link = await within(main).findByRole('link', { name: 'Qwen3-27B_cp01' })
  expect(link.getAttribute('href')).toBe(
    instanceProfileModelHref(PROFILE, SHADOW_B),
  )
})

// ── 88.29: the English of the strings this slice owns ───────────────────

const WORDS: Array<[string, string]> = [
  [
    'instance-profile-entry-summary',
    'A configuration of {0} in the instance profile {1}, on the server profile {2}.',
  ],
  [
    'instance-profile-entry-name-locked',
    'Clients select it by the name {0}. The name is fixed when a configuration is added.',
  ],
  [
    'instance-profile-entry-split',
    "This page sets this configuration's context, GPUs, layers, batch and cache. Its file, sampling, chat template and speculation are in the model profile {0}, shared by every configuration of it.",
  ],
  [
    'instance-profile-entry-duplicate-hint',
    'To serve this model again here with other hardware settings, use Add another configuration in the list of {0}.',
  ],
  [
    'model-profile-placement-elsewhere',
    'Context, GPUs, layers, batch and cache are set for each configuration of this model, in the instance profile that holds it:',
  ],
  [
    'model-profile-placement-none',
    'No instance profile serves this model yet: add it to one in {0}, which asks the name clients select. Until then it is only a template.',
  ],
  ['model-profile-shadows-item', '{0} as {1}'],
  [
    'model-profile-delete-blocked',
    'Cannot be deleted while it has configurations: remove each from its instance profile first, listed above.',
  ],
  [
    'api-model-profile-assigned',
    '{0} has configurations in {1}, so it cannot be deleted. Remove each configuration from its instance profile first.',
  ],
]

test.each(WORDS)(
  '88.29 (amended by 90.14): en_US.json holds the brief words of %s',
  (key, words) => {
    const table: Record<string, string> = strings
    expect(table[key], 'the words of the brief').toBe(words)
  },
)

test('88.29: en_US.json holds no instance-profile-duplicate key (retired by 88b, the entry sentences name the Shadow)', () => {
  const table: Record<string, string> = strings
  expect(
    Object.keys(table).filter((k) =>
      k.startsWith('instance-profile-duplicate'),
    ),
    'no retired duplicate key',
  ).toEqual([])
})

// ── Review of 88c: the defect the coordinator decided (decision 5) ─────

test('88.19: while names are unread the entry summary names the original by its id, never an empty name (88c review, decision 5)', async () => {
  const { main } = await mount(instanceProfileModelHref(PROFILE, SHADOW_B), {
    profileNames: reply(503, { key: 'client-unavailable', args: [] }),
    instanceProfileModelEntry: () =>
      reply(
        200,
        instanceProfileModelEntryDoc(
          {},
          {
            profile: PROFILE,
            model: SOURCE,
            name: 'Qwen3-27B_cp01',
            shadowOf: { id: SOURCE, name: null },
          },
        ),
      ),
  })
  await within(main).findByRole('heading', { level: 1, name: 'Qwen3-27B_cp01' })
  await waitFor(() =>
    expect(text(main.querySelector('#instance-profile-entry-summary'))).toMatch(
      new RegExp(`^A configuration of ${SOURCE} in `),
    ),
  )
  expect(
    text(main.querySelector('#instance-profile-entry-summary')),
    'no empty name between of and in',
  ).not.toMatch(/of\s+in /)
})

// ── Review of 88c: the summary while the names store is unread (decision 4) ─

test('88.19: while the names store is unread the summary names the original by its id, never an empty name (88 review, decision 4)', async () => {
  const h = held()
  const { main, bff } = await mount(
    instanceProfileModelHref(PROFILE, SHADOW_B),
    {
      profileNames: () => h.answer(),
      instanceProfileModelEntry: () =>
        reply(
          200,
          instanceProfileModelEntryDoc(
            {},
            {
              profile: PROFILE,
              model: SOURCE,
              name: 'Qwen3-27B_cp01',
              shadowOf: { id: SOURCE, name: null },
            },
          ),
        ),
    },
  )
  await within(main).findByRole('heading', { level: 1, name: 'Qwen3-27B_cp01' })
  await quiet(bff)
  expect(text(main.querySelector('#instance-profile-entry-summary'))).toMatch(
    new RegExp(`^A configuration of ${SOURCE} in `),
  )
  h.resolve(reply(200, NAMES))
  await quiet(bff)
})
